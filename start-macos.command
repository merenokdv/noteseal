#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

pause_if_needed() {
  if [[ -t 0 ]]; then
    echo
    read -r -p "Нажмите Enter, чтобы закрыть окно."
  fi
}

fail() {
  echo
  echo "$1"
  pause_if_needed
  exit 1
}

have() {
  command -v "$1" >/dev/null 2>&1
}

load_cargo() {
  if [[ -f "$HOME/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
  fi
  export PATH="$HOME/.cargo/bin:$PATH"
}

echo "NoteSeal"
echo "Сейчас проверю Mac и поставлю то, чего не хватает."
echo

if ! have git || ! xcode-select -p >/dev/null 2>&1; then
  echo "Ставлю инструменты Apple. В них есть Git и всё нужное для сборки."
  echo "Если откроется окно, нажмите «Установить» и дождитесь конца."
  xcode-select --install >/dev/null 2>&1 || true
  echo "Когда установка закончится, вернитесь в это окно и нажмите Enter."
  read -r -p ""
  if ! have git; then
    fail "Git всё ещё не найден. Установите инструменты Apple и запустите файл ещё раз."
  fi
fi

echo "Git уже есть."

load_cargo
if ! have cargo; then
  echo "Ставлю Rust. Это нужно один раз, чтобы собрать NoteSeal."
  if ! have curl; then
    fail "Не найден curl. Без него нельзя скачать Rust."
  fi
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  load_cargo
fi

if ! have cargo; then
  fail "Rust установился, но команда cargo не находится. Закройте окно и запустите файл ещё раз."
fi

echo "Rust уже есть."
echo
echo "Собираю NoteSeal. Первый раз это может занять несколько минут."
cargo install --path "$ROOT" --locked --force

if ! have noteseal; then
  fail "NoteSeal собрался, но программа не находится. Закройте окно и запустите файл ещё раз."
fi

echo
echo "Открываю NoteSeal. Это окно не закрывайте, пока пользуетесь программой."
echo
exec noteseal
