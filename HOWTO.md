# Как пользоваться medevl-vault

`medevl-vault` шифрует локальную папку с заметками перед отправкой в git. На компьютере файлы остаются обычными: Obsidian открывает их как раньше. На GitHub попадает только ciphertext.

Программа рассчитана на одну угрозу: утечка или взлом git-аккаунта. Рабочая папка на Mac не шифруется.

Исходный код этой программы можно держать в публичном репозитории. Зашифрованные заметки кладите только в отдельный **private**-репозиторий.

## Что где лежит

| Место | Что это | Можно ли пушить на GitHub |
| --- | --- | --- |
| Папка заметок, например `~/medevl` | Обычные `.md`, картинки, PDF | Нет, если там открытый текст |
| `~/medevl-encrypted` | Зашифрованный git store | Да, только в private repo |
| Репозиторий `medevl-vault` | Исходный код программы | Да, можно public |
| Passphrase и recovery key | Секреты | Никогда |

После `init` пути запоминаются в:

```text
~/Library/Application Support/medevl-vault/config.toml
```

Там же локальное состояние синхронизации `state.json`. Эти файлы на GitHub не отправляются.

## Что программа прячет

На remote не должно быть видно:

- текст заметок и содержимое вложений
- исходные имена файлов и папок

В encrypted store файлы выглядят так:

```text
vault.meta
manifest.enc
objects/ab/abcdef....bin
```

`vault.meta` хранит параметры KDF и ключ данных в обёрнутом виде. Без passphrase или recovery key из него нельзя получить доступ к заметкам.

Коммиты encrypted store называются нейтрально, например `vault: sync encrypted snapshot`. Имена заметок в сообщения коммитов не попадают.

## Что программа пропускает

В синхронизацию не входят:

- `.git/`
- `.DS_Store`, `Thumbs.db`
- `.obsidian/workspace.json`
- `.obsidian/workspace-mobile.json`
- `.obsidian/cache/`
- `.obsidian/.trash/`
- `conflict-files-obsidian-git.md`

Остальные файлы vault шифруются, включая вложения и большую часть `.obsidian`.

## Установка

Нужны Rust, Git и macOS Keychain.

```bash
git clone git@github.com:merenokdv/medevl-vault.git
cd medevl-vault
cargo install --path .
```

Проверка:

```bash
medevl-vault --help
```

Если команда не находится, добавьте Cargo в PATH:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

## Passphrase и recovery key

**Passphrase** — основной секрет. Им вы пользуетесь каждый день. Минимум 12 символов. Лучше длинная фраза, а не короткий PIN: украденный private repo можно перебирать офлайн.

**Recovery key** — запасной ключ. Программа показывает его один раз при `init`. Он нужен только если passphrase забыта. Для обычных `push` и `pull` recovery key не требуется.

Если есть passphrase, доступ к файлам есть и без recovery key.

Если потеряны и passphrase, и recovery key, расшифровать архив нельзя.

Не храните эти секреты:

- в заметках
- в git
- в чатах
- в том же GitHub-аккаунте

Recovery key лучше записать офлайн.

После успешного unlock ключ данных кладётся в macOS Keychain. Следующие команды на этом Mac могут пройти без повторного ввода passphrase. `medevl-vault lock` удаляет ключ из Keychain.

## Первый запуск

Перейдите в папку заметок или укажите пути явно.

```bash
cd ~/medevl
medevl-vault init
```

То же самое с явными путями:

```bash
medevl-vault init --vault ~/medevl --store ~/medevl-encrypted
```

Программа попросит passphrase дважды и напечатает recovery key. Сразу сохраните его.

`init` создаёт пустой encrypted store. Сами заметки ещё не шифруются, пока вы не сделаете `push`.

Важно: текущий git в папке заметок после этого больше не используйте для облака. Иначе открытые файлы снова уйдут на remote.

## Зашифровать и сохранить локально

```bash
medevl-vault push
```

Команда:

1. разблокирует vault
2. шифрует новые и изменённые файлы
3. удаляет blob удалённых файлов
4. обновляет зашифрованный манифест
5. делает commit в `~/medevl-encrypted`

Пока remote не задан, ничего на GitHub не уходит.

Проверка:

```bash
medevl-vault status
ls ~/medevl-encrypted
```

В `~/medevl-encrypted` не должно быть `.md` с вашими названиями заметок.

## Подключить private GitHub repo для ciphertext

Создайте **новый пустой private** репозиторий. Не используйте старый repo, где уже лежала открытая история заметок.

Пример: `medevl-encrypted`.

```bash
gh repo create medevl-encrypted --private --source ~/medevl-encrypted --remote origin
```

Если remote добавляете вручную:

```bash
medevl-vault remote git@github.com:USER/medevl-encrypted.git
```

Повторный `push` уже отправит ciphertext:

```bash
medevl-vault push
```

Публичный репозиторий для зашифрованных заметок лучше не использовать. Private плюс шифрование.

## Каждый день

Пишете в Obsidian как обычно.

Отправить изменения:

```bash
medevl-vault push
```

Забрать изменения с другого компьютера или после работы в другом месте:

```bash
medevl-vault pull
```

Посмотреть, есть ли локальные правки:

```bash
medevl-vault status
```

`status` показывает количество добавленных, изменённых и удалённых файлов, без расшифровки на remote.

## Pull и конфликты

`pull` делает fast-forward encrypted store, затем расшифровывает файлы обратно в vault.

Если локальный файл не менялся с прошлой синхронизации, он просто обновляется.

Если и локальная копия, и remote изменились, программа не затирает ваш файл. Рядом появится копия вида:

```text
note.remote-conflict-20261224-120000.md
```

Сверьте обе версии вручную и удалите лишнюю.

Если remote удалил файл, а локально вы его не меняли, `pull` удалит локальную копию. Если локально файл менялся, он останется.

## Новый компьютер

1. Установите `medevl-vault`.
2. Склонируйте **encrypted** private repo в `~/medevl-encrypted`. Не клонируйте его поверх папки заметок.
3. Создайте пустую папку vault, например `~/medevl`.
4. Привяжите пути командой `attach`, затем расшифруйте.

```bash
mkdir -p ~/medevl
git clone git@github.com:USER/medevl-encrypted.git ~/medevl-encrypted
cd ~/medevl
medevl-vault attach --vault ~/medevl --store ~/medevl-encrypted
medevl-vault unlock
medevl-vault pull
```

`init` на новой машине не нужен: ключи уже лежат в encrypted store. `pull` восстановит заметки из ciphertext.

## Сменить passphrase

```bash
medevl-vault passwd
```

Нужен текущий unlock. Файлы заново не перешифровываются: меняется только обёртка ключа. Recovery key продолжает работать.

## Если забыли passphrase

```bash
medevl-vault unlock --recovery
medevl-vault passwd
```

После этого снова пользуйтесь новой passphrase.

## Lock

```bash
medevl-vault lock
```

Удаляет ключ из Keychain. Заметки на диске остаются открытыми: программа защищает git, а не локальную папку.

## Старые private repo с открытыми заметками

Если раньше заметки уже пушились без шифрования, старая история на GitHub и Bitbucket читается при взломе аккаунта. Новые зашифрованные коммиты это не закрывают.

Правильный порядок:

1. Сделать `init` и локальный `push`.
2. Создать новый private repo для ciphertext.
3. Проверить `push` и `pull`.
4. Только после этого удалить старые plaintext-репозитории.

Не удаляйте старый облачный бэкап, пока не убедитесь, что из encrypted store заметки восстанавливаются.

## Чего не делать

- Не пушьте папку заметок обычным `git push`.
- Не кладите encrypted store внутрь vault.
- Не коммитьте passphrase, recovery key, `config.toml` и `state.json`.
- Не используйте короткий PIN вместо passphrase.
- Не публикуйте encrypted notes repo.
- Не делайте `git add` внутри vault для облачного бэкапа.

Обычный git в папке заметок лучше отключить от старых remote, когда encrypted-схема заработает.

## Команды коротко

```bash
medevl-vault init
medevl-vault push
medevl-vault pull
medevl-vault status
medevl-vault remote git@github.com:USER/medevl-encrypted.git
medevl-vault attach
medevl-vault unlock
medevl-vault unlock --recovery
medevl-vault lock
medevl-vault passwd
```

## Если что-то сломалось

`vault is not initialized`  
Сначала `init` на первой машине или `attach` на новой.

`vault is locked; pass a passphrase`  
Введите passphrase или выполните `unlock`.

`wrong passphrase or damaged data`  
Проверьте раскладку и сам пароль. Либо используйте recovery key.

`remote has new commits; run pull first`  
Сначала `pull`, потом снова `push`.

`encrypted store is already initialized`  
Повторный `init` не нужен. На новой машине используйте `attach`, затем `unlock` и `pull`.

`passphrase must be at least 12 characters`  
Задайте более длинную фразу.
