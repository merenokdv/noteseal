use crate::crypto::SecretKey;
use crate::sync;
use anyhow::{Context, Result};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const INDEX: &str = include_str!("ui.html");
static SESSION: Mutex<Option<SecretKey>> = Mutex::new(None);

pub fn launch() -> Result<()> {
    let mut token_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut token_bytes);
    let token = hex::encode(token_bytes);
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let port = server.server_addr().to_ip().context("no local port")?.port();
    let url = format!("http://127.0.0.1:{port}/?t={token}");
    println!("NoteSeal открыт: {url}");
    if !crate::env::flag("NOTESEAL_NO_BROWSER", "MEDEVL_VAULT_NO_BROWSER") {
        crate::platform::open_url(&url);
    }

    for request in server.incoming_requests() {
        if let Err(err) = handle(request, &token) {
            eprintln!("ui error: {err:#}");
        }
    }
    Ok(())
}

fn handle(mut request: Request, token: &str) -> Result<()> {
    let url = request.url().to_string();
    if request.method() == &Method::Get && (url == "/" || url.starts_with("/?")) {
        return html(request, INDEX);
    }

    if !authorized(&request, token) {
        return json_response(request, 403, json!({"ok": false, "error": "Нет доступа к NoteSeal"}));
    }

    let path = url.split('?').next().unwrap_or(&url).to_string();
    let body = read_body(&mut request)?;
    let result = match (request.method(), path.as_str()) {
        (&Method::Get, "/api/status") => api_status(),
        (&Method::Post, "/api/pick-folder") => api_pick_folder(),
        (&Method::Post, "/api/init") => api_init(&body),
        (&Method::Post, "/api/restore") => api_restore(&body),
        (&Method::Post, "/api/unlock") => api_unlock(&body),
        (&Method::Post, "/api/push") => api_push(),
        (&Method::Post, "/api/pull") => api_pull(),
        (&Method::Post, "/api/remote") => api_remote(&body),
        (&Method::Post, "/api/passwd") => api_passwd(&body),
        (&Method::Post, "/api/lock") => api_lock(),
        _ => Err(anyhow::anyhow!("Неизвестная команда")),
    };

    match result {
        Ok(value) => json_response(request, 200, value),
        Err(err) => json_response(
            request,
            400,
            json!({"ok": false, "error": human_error(&err.to_string())}),
        ),
    }
}

fn authorized(request: &Request, token: &str) -> bool {
    request.headers().iter().any(|header| {
        header.field.equiv("X-NoteSeal-Token") && header.value.as_str() == token
    })
}

fn read_body(request: &mut Request) -> Result<Value> {
    let mut buf = String::new();
    request.as_reader().read_to_string(&mut buf)?;
    if buf.trim().is_empty() {
        return Ok(json!({}));
    }
    Ok(serde_json::from_str(&buf)?)
}

fn api_status() -> Result<Value> {
    let dash = sync::dashboard()?;
    Ok(json!({
        "ok": true,
        "ready": dash.ready,
        "vault_path": dash.vault_path,
        "store_path": dash.store_path,
        "remote": dash.remote,
        "added": dash.added,
        "changed": dash.changed,
        "deleted": dash.deleted,
        "unlocked": dash.unlocked
    }))
}

fn api_pick_folder() -> Result<Value> {
    match crate::platform::pick_folder() {
        Some(path) => Ok(json!({"ok": true, "path": path.display().to_string()})),
        None => Ok(json!({"ok": true, "path": Value::Null})),
    }
}

#[derive(Deserialize)]
struct InitBody {
    vault: String,
    passphrase: String,
}

fn api_init(body: &Value) -> Result<Value> {
    let body: InitBody = serde_json::from_value(body.clone())?;
    let vault = crate::config::expand_path(&body.vault)?;
    let store = sync::default_store_path(&vault)?;
    let recovery = sync::init_vault(&vault, &store, &body.passphrase)?;
    remember(sync::unlock(Some(&body.passphrase), None)?)?;
    Ok(json!({"ok": true, "recovery": recovery, "store": store.display().to_string()}))
}

#[derive(Deserialize)]
struct UnlockBody {
    passphrase: Option<String>,
    recovery: Option<String>,
}

#[derive(Deserialize)]
struct RestoreBody {
    remote: String,
    vault: String,
    passphrase: Option<String>,
    recovery: Option<String>,
}

fn api_restore(body: &Value) -> Result<Value> {
    let body: RestoreBody = serde_json::from_value(body.clone())?;
    let vault = crate::config::expand_path(&body.vault)?;
    let report = sync::restore_from_remote(
        &body.remote,
        &vault,
        body.passphrase.as_deref(),
        body.recovery.as_deref(),
    )?;
    remember(sync::unlock(
        body.passphrase.as_deref(),
        body.recovery.as_deref(),
    )?)?;
    Ok(json!({
        "ok": true,
        "written": report.written,
        "conflicts": report.conflicts,
        "removed": report.removed,
        "vault_path": vault.display().to_string()
    }))
}

fn api_unlock(body: &Value) -> Result<Value> {
    let body: UnlockBody = serde_json::from_value(body.clone())?;
    remember(sync::unlock(body.passphrase.as_deref(), body.recovery.as_deref())?)?;
    Ok(json!({"ok": true}))
}

fn remember(dek: SecretKey) -> Result<()> {
    *SESSION.lock().map_err(|_| anyhow::anyhow!("session lock"))? = Some(dek);
    Ok(())
}

fn ensure_unlocked() -> Result<SecretKey> {
    if let Ok(guard) = SESSION.lock() {
        if let Some(dek) = guard.as_ref() {
            return Ok(dek.clone());
        }
    }
    let dek = sync::unlock(None, None)?;
    remember(dek.clone())?;
    Ok(dek)
}

fn api_push() -> Result<Value> {
    let dek = ensure_unlocked()?;
    let report = sync::push(&dek)?;
    Ok(json!({
        "ok": true,
        "encrypted": report.encrypted,
        "unchanged": report.unchanged,
        "committed": report.committed,
        "remote_pushed": report.remote_pushed
    }))
}

fn api_pull() -> Result<Value> {
    let dek = ensure_unlocked()?;
    let report = sync::pull(&dek)?;
    Ok(json!({
        "ok": true,
        "written": report.written,
        "conflicts": report.conflicts,
        "removed": report.removed
    }))
}

#[derive(Deserialize)]
struct RemoteBody {
    url: String,
}

fn api_remote(body: &Value) -> Result<Value> {
    let body: RemoteBody = serde_json::from_value(body.clone())?;
    if body.url.trim().is_empty() {
        anyhow::bail!("Вставьте ссылку на репозиторий");
    }
    sync::set_remote(body.url.trim())?;
    Ok(json!({"ok": true}))
}

#[derive(Deserialize)]
struct PasswdBody {
    passphrase: String,
}

fn api_passwd(body: &Value) -> Result<Value> {
    let body: PasswdBody = serde_json::from_value(body.clone())?;
    let dek = ensure_unlocked()?;
    sync::change_passphrase(&dek, &body.passphrase)?;
    Ok(json!({"ok": true}))
}

fn api_lock() -> Result<Value> {
    sync::lock()?;
    if let Ok(mut guard) = SESSION.lock() {
        *guard = None;
    }
    Ok(json!({"ok": true}))
}

fn human_error(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("locked") || lower.contains("passphrase") && lower.contains("locked") {
        return "Нужна секретная фраза.".into();
    }
    if lower.contains("vault is locked") {
        return "Нужна секретная фраза.".into();
    }
    if lower.contains("wrong passphrase") || lower.contains("decryption failed") {
        return "Фраза не подошла.".into();
    }
    if lower.contains("at least 12") {
        return "Фраза слишком короткая. Нужно хотя бы 12 букв.".into();
    }
    if lower.contains("already initialized") {
        return "Эта папка уже настроена.".into();
    }
    if lower.contains("run pull first") {
        return "Сначала нажмите «Забрать», потом снова «Отправить».".into();
    }
    if lower.contains("not found") {
        return "Не могу найти выбранную папку.".into();
    }
    if lower.contains("git clone failed")
        || lower.contains("could not read from remote")
        || lower.contains("authentication failed")
        || lower.contains("permission denied")
        || lower.contains("repository not found")
    {
        return "GitHub не пустил. Проверьте ссылку и вход в GitHub на этом компьютере.".into();
    }
    if lower.contains("remote is not a noteseal store") || lower.contains("this folder is not a noteseal store")
    {
        return "По этой ссылке нет закрытых заметок NoteSeal. Нужен private-репозиторий с закрытой копией.".into();
    }
    if lower.contains("store path already exists") {
        return "Рядом с этой папкой уже лежит закрытая копия. Выберите другую папку для заметок.".into();
    }
    raw.to_string()
}

fn html(request: Request, body: &str) -> Result<()> {
    let response = Response::from_string(body).with_header(
        Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap(),
    );
    request.respond(response)?;
    Ok(())
}

fn json_response(request: Request, status: u16, value: Value) -> Result<()> {
    let response = Response::from_string(value.to_string())
        .with_status_code(StatusCode(status))
        .with_header(Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap());
    request.respond(response)?;
    Ok(())
}
