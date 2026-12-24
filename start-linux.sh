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

need_sudo() {
  if [[ "$(id -u)" -eq 0 ]]; then
    "$@"
  elif have sudo; then
    sudo "$@"
  else
    fail "Нужны права администратора, чтобы поставить недостающие программы."
  fi
}

install_linux_packages() {
  echo "Ставлю Git и программы для сборки, если их ещё нет."
  if have apt-get; then
    need_sudo apt-get update
    need_sudo apt-get install -y git build-essential pkg-config libdbus-1-dev curl libgtk-3-dev
  elif have dnf; then
    need_sudo dnf install -y git gcc gcc-c++ make pkg-config dbus-devel curl gtk3-devel
  elif have pacman; then
    need_sudo pacman -Sy --needed --noconfirm git base-devel pkgconf dbus curl gtk3
  elif have zypper; then
    need_sudo zypper install -y git gcc gcc-c++ make pkg-config dbus-1-devel curl gtk3-devel
  else
    fail "Не узнаю этот Linux. Поставьте Git, компилятор и curl, потом запустите файл ещё раз."
  fi
}

echo "NoteSeal"
echo "Сейчас проверю Linux и поставлю то, чего не хватает."
echo

if ! have git || ! have cc || ! have curl || ! have pkg-config; then
  install_linux_packages
fi

if ! have git; then
  fail "Git всё ещё не найден."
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
