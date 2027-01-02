#!/bin/sh
# Installs pkscan on macOS and Linux:
#
#   curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Kazuki-tam/package-scanner-cli/releases/latest/download/pkscan-installer.sh | sh
#
# PKSCAN_INSTALL_DIR names another folder than ~/.local/bin. The release fills in the version and the
# checksums, so this file installs that version alone, and refuses any other content.

set -eu

version="@VERSION@"
# Only the tests name another address, on the same machine.
protocols="=https${PKSCAN_DOWNLOAD_URL:+,http}"
base_url="${PKSCAN_DOWNLOAD_URL:-https://github.com/Kazuki-tam/package-scanner-cli/releases/download/v$version}"

fail() {
  echo "error: $1" >&2
  exit 1
}

# With limits on the time, so that a connection that hangs does not hold up a build.
download() {
  if command -v curl >/dev/null 2>&1; then
    curl --proto "$protocols" --tlsv1.2 -LsSf --retry 3 --connect-timeout 30 --max-time 300 -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -T 30 -O "$2" "$1"
  else
    fail "curl or wget is needed"
  fi
}

get_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "sha256sum or shasum is needed to check the download"
  fi
}

# Everything is in a function that the last line calls, so that a download that was cut off does nothing.
main() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) name="darwin-arm64" expected="@SHA256_DARWIN_ARM64@" ;;
    Darwin-x86_64) name="darwin-x64" expected="@SHA256_DARWIN_X64@" ;;
    Linux-aarch64 | Linux-arm64) name="linux-arm64" expected="@SHA256_LINUX_ARM64@" ;;
    Linux-x86_64) name="linux-x64" expected="@SHA256_LINUX_X64@" ;;
    *) fail "there is no build for $(uname -s) on $(uname -m)" ;;
  esac
  directory="${PKSCAN_INSTALL_DIR:-${HOME:?}/.local/bin}"

  temporary="$(mktemp -d)"
  trap 'rm -rf "$temporary"' EXIT
  trap 'exit 1' HUP INT TERM
  echo "Downloading pkscan $version for $name"
  download "$base_url/pkscan-$name.tar.gz" "$temporary/pkscan.tar.gz" ||
    fail "the download failed"
  [ "$(get_sha256 "$temporary/pkscan.tar.gz")" = "$expected" ] ||
    fail "the download does not match its checksum, so nothing was installed"
  tar -xzf "$temporary/pkscan.tar.gz" -C "$temporary" pkscan

  mkdir -p "$directory"
  # It can end up in PATH, where a relative one would depend on the directory.
  directory="$(cd "$directory" && pwd)"
  cp "$temporary/pkscan" "$directory/.pkscan.new"
  chmod 755 "$directory/.pkscan.new"
  # Tried first, so that one that does not start replaces none that does.
  installed="$("$directory/.pkscan.new" --version)" || {
    rm -f "$directory/.pkscan.new"
    fail "pkscan does not start from $directory"
  }
  # In one step, because a running program cannot be written over.
  mv -f "$directory/.pkscan.new" "$directory/pkscan"
  echo "Installed $installed to $directory/pkscan"

  case ":$PATH:" in
    *":$directory:"*) ;;
    *) echo "Add $directory to your PATH to run it as pkscan:
  export PATH=\"$directory:\$PATH\"" ;;
  esac
}

main
