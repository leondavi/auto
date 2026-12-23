#!/bin/sh
# Install auto on macOS or Linux from the latest GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
#
# Options (environment variables):
#   AUTO_VERSION=v0.2.0      install a specific release instead of the latest
#   AUTO_INSTALL_DIR=~/bin   where to put the `auto` command
#   AUTO_REPO=owner/repo     install from a fork
#
# Puts the binary in /usr/local/bin when writable, else ~/.local/bin. The
# download is checked against the release's SHA256SUMS first.
# Your flows live in ~/.auto, created with starter flows on first use (auto ui asks first).

set -eu

REPO="${AUTO_REPO:-leondavi/auto}"
VERSION="${AUTO_VERSION:-latest}"

say()  { printf '\033[1;38;2;96;165;250m◆\033[0m %s\n' "$*"; }
die()  { printf '\033[31merror\033[0m %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
  Darwin) os="apple-darwin" ;;
  Linux)  os="unknown-linux-gnu" ;;
  *) die "unsupported system $(uname -s) — on Windows use scripts/install.ps1" ;;
esac
case "$(uname -m)" in
  arm64|aarch64) arch="aarch64" ;;
  x86_64|amd64)  arch="x86_64" ;;
  *) die "unsupported CPU $(uname -m)" ;;
esac
asset="auto-$arch-$os.tar.gz"

if [ "$VERSION" = "latest" ]; then
  base="https://github.com/$REPO/releases/latest/download"
else
  base="https://github.com/$REPO/releases/download/$VERSION"
fi
url="$base/$asset"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

# download <url> <file>
download() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -q "$1" -O "$2"
  else
    die "curl or wget is required"
  fi
}

# sha256 <file>: its SHA-256, in hex.
sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    die "sha256sum or shasum is required to check the download"
  fi
}

say "Downloading $asset ($VERSION)"
download "$url" "$tmp/$asset" || die "download failed: $url"

# Every release publishes SHA256SUMS: refuse a file that doesn't match it.
download "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "download failed: $base/SHA256SUMS"
expected="$(awk -v f="$asset" '$2 == f || $2 == "*" f { print $1; exit }' "$tmp/SHA256SUMS")"
[ -n "$expected" ] || die "SHA256SUMS lists no checksum for $asset"
actual="$(sha256 "$tmp/$asset")"
[ "$actual" = "$expected" ] || die "checksum mismatch for $asset (expected $expected, got $actual) — try again; if it persists, report it"
say "Checksum verified"

tar -xzf "$tmp/$asset" -C "$tmp"

dir="${AUTO_INSTALL_DIR:-}"
if [ -z "$dir" ]; then
  if [ -w /usr/local/bin ]; then dir=/usr/local/bin; else dir="$HOME/.local/bin"; fi
fi
mkdir -p "$dir"
install -m 755 "$tmp/auto" "$dir/auto"
say "Installed $("$dir/auto" --version) to $dir/auto"

case ":$PATH:" in
  *":$dir:"*) ;;
  *) printf '\n  %s is not on your PATH. Add this to your shell profile:\n    export PATH="%s:$PATH"\n' "$dir" "$dir" ;;
esac

printf '\n  Next:\n    auto --scan     find the agent CLIs you have\n    auto ui         browse, run and configure\n\n'
