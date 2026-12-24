use anyhow::{anyhow, bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
pub const SALT_LEN: usize = 16;
const META_VERSION: u32 = 1;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey(pub [u8; KEY_LEN]);

impl SecretKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        rand::thread_rng().fill_bytes(&mut bytes);
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != KEY_LEN {
            bail!("invalid key length");
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KdfParams {
    pub salt_hex: String,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl KdfParams {
    pub fn production() -> Self {
        Self {
            salt_hex: hex::encode(random_bytes::<SALT_LEN>()),
            m_cost_kib: 64 * 1024,
            t_cost: 3,
            p_cost: 1,
        }
    }

    pub fn fast_for_tests() -> Self {
        Self {
            salt_hex: hex::encode(random_bytes::<SALT_LEN>()),
            m_cost_kib: 8 * 1024,
            t_cost: 1,
            p_cost: 1,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WrappedKey {
    pub nonce_hex: String,
    pub ciphertext_hex: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultMeta {
    pub version: u32,
    pub kdf: KdfParams,
    pub wrapped_dek_pass: WrappedKey,
    pub wrapped_dek_recovery: WrappedKey,
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
}

pub fn derive_kek(passphrase: &str, kdf: &KdfParams) -> Result<SecretKey> {
    if passphrase.is_empty() {
        bail!("passphrase is empty");
    }
    let salt = hex::decode(&kdf.salt_hex).context("invalid kdf salt")?;
    let params = Params::new(kdf.m_cost_kib, kdf.t_cost, kdf.p_cost, Some(KEY_LEN))
        .map_err(|e| anyhow!("invalid argon2 params: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon
        .hash_password_into(passphrase.as_bytes(), &salt, &mut out)
        .map_err(|e| anyhow!("argon2 failed: {e}"))?;
    Ok(SecretKey(out))
}

pub fn wrap_key(wrapping: &SecretKey, dek: &SecretKey, aad: &[u8]) -> Result<WrappedKey> {
    let blob = encrypt(&wrapping.0, &dek.0, aad)?;
    Ok(WrappedKey {
        nonce_hex: hex::encode(&blob[..NONCE_LEN]),
        ciphertext_hex: hex::encode(&blob[NONCE_LEN..]),
    })
}

pub fn unwrap_key(wrapping: &SecretKey, wrapped: &WrappedKey, aad: &[u8]) -> Result<SecretKey> {
    let mut blob = hex::decode(&wrapped.nonce_hex).context("invalid wrapped nonce")?;
    blob.extend(hex::decode(&wrapped.ciphertext_hex).context("invalid wrapped ciphertext")?);
    let plain = decrypt(&wrapping.0, &blob, aad)?;
    SecretKey::from_slice(&plain)
}

pub fn encrypt(key: &[u8; KEY_LEN], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce_bytes = random_bytes::<NONCE_LEN>();
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| anyhow!("encryption failed"))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt(key: &[u8; KEY_LEN], blob: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if blob.len() < NONCE_LEN + 16 {
        bail!("ciphertext is truncated");
    }
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = XNonce::from_slice(&blob[..NONCE_LEN]);
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: &blob[NONCE_LEN..],
                aad,
            },
        )
        .map_err(|_| anyhow!("decryption failed: wrong passphrase or damaged data"))
}

pub fn blob_id(dek: &SecretKey, relative_path: &str) -> Result<String> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(&dek.0).context("hmac key")?;
    mac.update(relative_path.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn recovery_key_generate() -> String {
    format!("rec_{}", hex::encode(random_bytes::<KEY_LEN>()))
}

pub fn recovery_key_to_secret(recovery: &str) -> Result<SecretKey> {
    let trimmed = recovery.trim();
    let hex_part = trimmed
        .strip_prefix("rec_")
        .ok_or_else(|| anyhow!("recovery key must start with rec_"))?;
    let bytes = hex::decode(hex_part).context("invalid recovery key")?;
    SecretKey::from_slice(&bytes)
}

pub fn new_meta(
    passphrase: &str,
    dek: &SecretKey,
    recovery: &str,
    kdf: KdfParams,
) -> Result<VaultMeta> {
    let kek = derive_kek(passphrase, &kdf)?;
    let recovery_key = recovery_key_to_secret(recovery)?;
    Ok(VaultMeta {
        version: META_VERSION,
        wrapped_dek_pass: wrap_key(&kek, dek, b"dek-pass")?,
        wrapped_dek_recovery: wrap_key(&recovery_key, dek, b"dek-recovery")?,
        kdf,
    })
}

pub fn unlock_with_passphrase(meta: &VaultMeta, passphrase: &str) -> Result<SecretKey> {
    if meta.version != META_VERSION {
        bail!("unsupported vault meta version {}", meta.version);
    }
    let kek = derive_kek(passphrase, &meta.kdf)?;
    unwrap_key(&kek, &meta.wrapped_dek_pass, b"dek-pass")
}

pub fn unlock_with_recovery(meta: &VaultMeta, recovery: &str) -> Result<SecretKey> {
    let recovery_key = recovery_key_to_secret(recovery)?;
    unwrap_key(&recovery_key, &meta.wrapped_dek_recovery, b"dek-recovery")
}

pub fn rewrap_passphrase(meta: &mut VaultMeta, dek: &SecretKey, new_passphrase: &str) -> Result<()> {
    meta.kdf = if std::env::var("MEDEVL_VAULT_FAST_KDF").ok().as_deref() == Some("1") {
        KdfParams::fast_for_tests()
    } else {
        KdfParams::production()
    };
    let kek = derive_kek(new_passphrase, &meta.kdf)?;
    meta.wrapped_dek_pass = wrap_key(&kek, dek, b"dek-pass")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_wrap_and_encrypt() {
        let dek = SecretKey::generate();
        let kdf = KdfParams::fast_for_tests();
        let recovery = recovery_key_generate();
        let meta = new_meta("correct horse battery", &dek, &recovery, kdf).unwrap();
        let unlocked = unlock_with_passphrase(&meta, "correct horse battery").unwrap();
        assert_eq!(unlocked.0, dek.0);
        let recovered = unlock_with_recovery(&meta, &recovery).unwrap();
        assert_eq!(recovered.0, dek.0);
        let blob = encrypt(&dek.0, b"secret note", b"aad").unwrap();
        let plain = decrypt(&dek.0, &blob, b"aad").unwrap();
        assert_eq!(plain, b"secret note");
        assert!(unlock_with_passphrase(&meta, "wrong").is_err());
    }
}
