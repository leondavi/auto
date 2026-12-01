# Packaging and releases

| Command | Produces in `dist/` |
|---|---|
| `./scripts/build.sh` on macOS | `auto_<v>_<arch>.dmg` (auto.app + the `auto` command) and `auto-<target>.tar.gz`; `--universal` for one Apple Silicon + Intel image; `--target <triple>` to cross-build. |
| `./scripts/build.sh` on Linux | `auto_<v>_<arch>.deb` and `auto-<target>.tar.gz`. |
| `.\scripts\build.ps1` on Windows | `auto_<v>_x64-setup.exe` (per-user NSIS installer; adds auto to PATH, Start-menu entry, uninstaller) and `auto-x86_64-pc-windows-msvc.zip`. Needs NSIS. |
| `./scripts/make_logo.py` | Regenerates `assets/logo.svg` and `assets/logo-wordmark.svg` (the wheel is generated geometry). |
| `./scripts/make_icons.sh` | Regenerates `assets/icons/` (icns, ico, png) from the logo. |

**macOS signing.** Without a Developer ID the app is signed ad-hoc, so the first launch needs right-click → Open. Set `APPLE_SIGNING_IDENTITY` (locally or as a repository secret) to sign with your certificate.

## Releasing

1. Set `version` in `Cargo.toml` (e.g. `0.1.0`) and merge to `main`.
2. Tag and push: `git tag v0.1.0 && git push origin v0.1.0`.
3. [`.github/workflows/release.yml`](../../.github/workflows/release.yml) checks the tag matches `Cargo.toml`, builds every installer on macOS (Apple Silicon and Intel), Windows and Linux (x64 and ARM), and creates a **draft** release with `SHA256SUMS`.
4. Review the draft and publish it. The install scripts and the GitHub Action (`leondavi/auto@v0.1.0`) then work against it.

CI ([`ci.yml`](../../.github/workflows/ci.yml)) runs formatting, clippy, tests and the packaging scripts on all three systems, plus an end-to-end test of the GitHub Action, on every push and pull request.
