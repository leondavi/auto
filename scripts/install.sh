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
# Puts the binary in /usr/local/bin when writable, else ~/.local/bin.
# Your flows live in ~/.auto, created with starter flows on first use (auto ui asks first).

set -eu

REPO="${AUTO_REPO:-leondavi/auto}"
VERSION="${AUTO_VERSION:-latest}"

say()  { printf '\033[1;38;2;222;190;128m◆\033[0m %s\n' "$*"; }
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
  url="https://github.com/$REPO/releases/latest/download/$asset"
else
  url="https://github.com/$REPO/releases/download/$VERSION/$asset"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "Downloading $asset ($VERSION)"
if command -v curl >/dev/null 2>&1; then
  curl -fsSL "$url" -o "$tmp/$asset" || die "download failed: $url"
elif command -v wget >/dev/null 2>&1; then
  wget -q "$url" -O "$tmp/$asset" || die "download failed: $url"
else
  die "curl or wget is required"
fi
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
