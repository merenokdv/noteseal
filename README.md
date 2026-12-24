# medevl-vault

CLI на Rust: локальные заметки остаются обычными файлами, в git уходит только ciphertext.

Подробная инструкция: [HOWTO.md](HOWTO.md)

## Коротко

```bash
cargo install --path .
cd ~/medevl
medevl-vault init
medevl-vault push
medevl-vault remote git@github.com:USER/medevl-encrypted.git
medevl-vault push
medevl-vault pull
```

Исходный код программы можно публиковать. Репозиторий с зашифрованными заметками держите private. Passphrase и recovery key в git не кладите.
