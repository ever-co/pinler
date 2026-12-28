#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Installs the program `pinler` for this user on Linux or macOS, after checking the download against its checksum.
#
#   sh install.sh
#
# PINLER_INSTALL_DIR     the folder for the program; ~/.local/bin by default
# PINLER_INSTALL_FROM    where the archives and SHA256SUMS are: an address or a folder
# PINLER_INSTALL_TARGET  the build to take, when the one chosen for this computer does not fit
set -eu

from="${PINLER_INSTALL_FROM:-https://github.com/ever-co/pinler/releases/latest/download}"
into="${PINLER_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
  printf 'pinler: %s\n' "$1" >&2
  exit 1
}

target_of() {
  machine=$(uname -m)
  case "$machine" in
    x86_64 | amd64) cpu=x86_64 ;;
    arm64 | aarch64) cpu=aarch64 ;;
    *) fail "There is no build for the processor $machine. Build it from the source: cargo install --git https://github.com/ever-co/pinler pinler" ;;
  esac
  system=$(uname -s)
  case "$system" in
    Linux) printf '%s-unknown-linux-gnu\n' "$cpu" ;;
    Darwin) printf '%s-apple-darwin\n' "$cpu" ;;
    MINGW* | MSYS* | CYGWIN*) fail "On Windows, run install.ps1 in PowerShell." ;;
    *) fail "There is no build for $system." ;;
  esac
}

# fetch NAME FILE: one file from where the archives are.
fetch() {
  case "$from" in
    http://* | https://*)
      if command -v curl >/dev/null 2>&1; then
        curl --fail --silent --show-error --location --output "$2" "$from/$1"
      elif command -v wget >/dev/null 2>&1; then
        wget --quiet --output-document="$2" "$from/$1"
      else
        fail "curl or wget is needed to download pinler."
      fi
      ;;
    *) cp "$from/$1" "$2" ;;
  esac || fail "$1 could not be fetched from $from."
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "sha256sum or shasum is needed to check the download."
  fi
}

target="${PINLER_INSTALL_TARGET:-$(target_of)}"
archive="pinler-$target.tar.gz"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' INT TERM

fetch SHA256SUMS "$work/SHA256SUMS"
fetch "$archive" "$work/$archive"
expected=$(awk -v name="$archive" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")
[ -n "$expected" ] || fail "SHA256SUMS lists no $archive."
actual=$(sha256_of "$work/$archive")
[ "$expected" = "$actual" ] || fail "The download of $archive does not match its checksum, so nothing was installed. Try again later."

(cd "$work" && tar -xzf "$archive" pinler) || fail "$archive could not be unpacked."
mkdir -p "$into"
cp "$work/pinler" "$into/pinler.new"
chmod 755 "$into/pinler.new"
mv -f "$into/pinler.new" "$into/pinler"
# The same program under its full name, which `ever pinler` starts.
ln -sf pinler "$into/ever-pinler"

printf 'Pinler is installed: %s\n' "$into/pinler"
case ":$PATH:" in
  *":$into:"*) ;;
  *) printf 'Add %s to PATH to type pinler anywhere.\n' "$into" ;;
esac
printf 'Next: pinler login\n'
