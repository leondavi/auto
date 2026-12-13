#!/usr/bin/env bash
# Build auto installers into dist/.
#
#   ./scripts/build.sh                    # installers for the machine you are on
#   ./scripts/build.sh macos              # .dmg (auto.app + the `auto` command) + .tar.gz
#   ./scripts/build.sh macos --universal  # one .dmg for Apple Silicon and Intel
#   ./scripts/build.sh linux              # .deb + .tar.gz   (Debian / Ubuntu)
#   ./scripts/build.sh --target <triple>  # cross-build, e.g. x86_64-apple-darwin
#
# Windows installers (.exe) are built with scripts/build.ps1 on Windows.
# The GitHub Actions workflow .github/workflows/release.yml builds every
# platform from one tag:  git tag v0.2.0 && git push origin v0.2.0

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

BOLD=$'\033[1m'; DIM=$'\033[2m'; ACCENT=$'\033[38;2;96;165;250m'; GREEN=$'\033[32m'; YELLOW=$'\033[33m'; RED=$'\033[31m'; OFF=$'\033[0m'
say()  { printf '%s◆%s %s\n' "$ACCENT$BOLD" "$OFF" "$*"; }
warn() { printf '%s warn%s %s\n' "$YELLOW" "$OFF" "$*"; }
die()  { printf '%serror%s %s\n' "$RED" "$OFF" "$*" >&2; exit 1; }

# ── arguments ────────────────────────────────────────────────────────────────

PLATFORM=""
TARGET=""
UNIVERSAL=0
while (( $# )); do
  case "$1" in
    macos|linux|windows) PLATFORM="$1" ;;
    --universal) UNIVERSAL=1 ;;
    --target) TARGET="${2:?--target needs a value}"; shift ;;
    -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
    *) die "unknown argument '$1' (see --help)" ;;
  esac
  shift
done

case "$(uname -s)" in
  Darwin) HOST=macos ;;
  MINGW*|MSYS*|CYGWIN*) HOST=windows ;;
  *) HOST=linux ;;
esac
PLATFORM="${PLATFORM:-$HOST}"

command -v cargo >/dev/null || die "Rust is not installed. See https://rustup.rs"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST="$ROOT/dist"
mkdir -p "$DIST"
say "auto $VERSION · host $HOST · building $PLATFORM${TARGET:+ ($TARGET)}"

# ── helpers ──────────────────────────────────────────────────────────────────

# Build the release binary; prints its path.
build_binary() {
  local target="$1"
  if [[ -n "$target" ]]; then
    rustup target add "$target" >/dev/null 2>&1 || true
    cargo build --release --locked --target "$target" >&2
    echo "target/$target/release/auto"
  else
    cargo build --release --locked >&2
    echo "target/release/auto"
  fi
}

# Host triple, e.g. aarch64-apple-darwin.
host_triple() { rustc -vV | sed -n 's/^host: //p'; }

# Plain-binary archive used by scripts/install.sh: auto-<triple>.tar.gz
make_tarball() {
  local bin="$1" triple="$2" stage
  stage="$(mktemp -d)"
  cp "$bin" "$stage/auto"
  cp README.md LICENSE "$stage/"
  tar -C "$stage" -czf "$DIST/auto-$triple.tar.gz" auto README.md LICENSE
  rm -rf "$stage"
}

# ── macOS ────────────────────────────────────────────────────────────────────

build_macos() {
  [[ "$HOST" == "macos" ]] || die "macOS disk images must be built on macOS."

  local bin arch triple
  if (( UNIVERSAL )); then
    say "Building for Apple Silicon and Intel"
    local arm x86
    arm="$(build_binary aarch64-apple-darwin)"
    x86="$(build_binary x86_64-apple-darwin)"
    bin="target/universal-apple-darwin/auto"
    mkdir -p "$(dirname "$bin")"
    lipo -create -output "$bin" "$arm" "$x86"
    arch="universal"; triple="universal-apple-darwin"
  else
    bin="$(build_binary "$TARGET")"
    triple="${TARGET:-$(host_triple)}"
    case "$triple" in
      aarch64-*) arch="aarch64" ;;
      x86_64-*) arch="x64" ;;
      *) die "unexpected macOS target $triple" ;;
    esac
  fi

  # auto.app: a launcher that opens the UI in Terminal, with the real
  # binary inside so the app can also install the `auto` command.
  local app="$DIST/macos/auto.app"
  rm -rf "$DIST/macos"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/bin"
  sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
  cp packaging/macos/auto-launcher "$app/Contents/MacOS/auto-launcher"
  cp "$bin" "$app/Contents/Resources/bin/auto"
  cp assets/icons/auto.icns "$app/Contents/Resources/auto.icns"
  chmod +x "$app/Contents/MacOS/auto-launcher" "$app/Contents/Resources/bin/auto"

  # Sign inside-out. Without a Developer ID, sign ad-hoc ("-") so Gatekeeper
  # shows the ordinary "unidentified developer" prompt (right-click → Open)
  # instead of calling an unsigned bundle "damaged".
  local identity="${APPLE_SIGNING_IDENTITY:--}"
  local opts=()
  [[ "$identity" != "-" ]] && opts=(--options runtime --timestamp)
  say "Signing (${identity/#-/ad-hoc})"
  codesign --force ${opts[@]+"${opts[@]}"} --sign "$identity" "$app/Contents/Resources/bin/auto"
  codesign --force ${opts[@]+"${opts[@]}"} --sign "$identity" "$app"
  codesign --verify --strict "$app"

  # Disk image: the app, a link to /Applications and a short read-me.
  # Built with hdiutil directly — no Finder scripting, so no "resource busy".
  local stage dmg="$DIST/auto_${VERSION}_${arch}.dmg"
  stage="$(mktemp -d)"
  cp -R "$app" "$stage/"
  ln -s /Applications "$stage/Applications"
  cp "packaging/macos/Read Me.txt" "$stage/"
  rm -f "$dmg"
  say "Creating $(basename "$dmg")"
  hdiutil create -quiet -srcfolder "$stage" -volname "auto $VERSION" -fs HFS+ -format UDZO -imagekey zlib-level=9 "$dmg"
  rm -rf "$stage"
  [[ "$identity" != "-" ]] && codesign --force --sign "$identity" "$dmg"

  make_tarball "$bin" "$triple"
}

# ── Linux ────────────────────────────────────────────────────────────────────

build_linux() {
  [[ "$HOST" == "linux" ]] || die "Linux packages must be built on Linux."
  local bin triple debarch
  bin="$(build_binary "$TARGET")"
  triple="${TARGET:-$(host_triple)}"
  case "$triple" in
    x86_64-*) debarch="amd64" ;;
    aarch64-*) debarch="arm64" ;;
    *) die "unexpected Linux target $triple" ;;
  esac
  make_tarball "$bin" "$triple"

  if ! command -v dpkg-deb >/dev/null; then
    warn "dpkg-deb not found — skipping the .deb (the .tar.gz is ready)"
    return
  fi
  local pkg
  pkg="$(mktemp -d)/auto"
  mkdir -p "$pkg/DEBIAN" "$pkg/usr/bin" "$pkg/usr/share/doc/auto" \
           "$pkg/usr/share/icons/hicolor/256x256/apps"
  install -m 755 "$bin" "$pkg/usr/bin/auto"
  install -m 644 README.md "$pkg/usr/share/doc/auto/README.md"
  install -m 644 LICENSE "$pkg/usr/share/doc/auto/copyright"
  install -m 644 assets/icons/auto-256.png "$pkg/usr/share/icons/hicolor/256x256/apps/auto.png"
  cat > "$pkg/DEBIAN/control" <<CONTROL
Package: auto
Version: $VERSION
Section: devel
Priority: optional
Architecture: $debarch
Maintainer: leondavi <leondavi@users.noreply.github.com>
Homepage: https://github.com/${AUTO_REPO:-leondavi/auto}
Description: Set the route once; auto drives the distance
 Run predefined AI-agent flows (prompts + skills + target files) through
 Claude Code, GitHub Copilot CLI, Gemini CLI, Codex or any agent CLI.
 Free and open source under the MIT License.
CONTROL
  local deb="$DIST/auto_${VERSION}_${debarch}.deb"
  dpkg-deb --build --root-owner-group "$pkg" "$deb" >/dev/null
  rm -rf "$(dirname "$pkg")"
}

# ── dispatch ─────────────────────────────────────────────────────────────────

case "$PLATFORM" in
  macos) build_macos ;;
  linux) build_linux ;;
  windows) die "Build the Windows installer with scripts/build.ps1 on Windows (or let the release workflow do it)." ;;
esac

say "Artifacts in dist/"
find "$DIST" -maxdepth 1 -type f \( -name '*.dmg' -o -name '*.deb' -o -name '*.tar.gz' -o -name '*.exe' -o -name '*.zip' \) | sort |
  while read -r f; do
    printf '   %s%s%s  %s(%s)%s\n' "$GREEN" "$(basename "$f")" "$OFF" "$DIM" "$(du -h "$f" | cut -f1 | tr -d ' ')" "$OFF"
  done
printf '\n%sDone.%s\n' "$GREEN$BOLD" "$OFF"
