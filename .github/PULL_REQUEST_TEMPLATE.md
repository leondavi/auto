## What and why

<!-- What does this change do, and why is it needed? Link the issue it fixes, if any (Fixes #123). -->

## How it was tested

<!-- What you ran, and anything you tried by hand. Runs of the binary used a scratch --home and AUTO_HISTORY_DIR. -->

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets --locked -- -D warnings`
- [ ] `cargo test --locked`
- [ ] `./scripts/build.sh` (or `scripts/build.ps1` on Windows)
- [ ] `cargo clippy --target x86_64-pc-windows-msvc --all-targets --locked -- -D warnings`, if you have the target
- [ ] New or changed behaviour has tests; no test runs a real agent CLI

## Checklist

- [ ] Docs under `docs/` and `agent_start_here.md` updated, if behaviour changed
- [ ] `CHANGELOG.md` has an entry under the next version
- [ ] No source file is over about 1,000 lines, and new modules start with a `//!` doc comment
- [ ] No secrets, tokens or private paths in the code, tests or docs

See [CONTRIBUTING.md](https://github.com/leondavi/auto/blob/main/CONTRIBUTING.md) for details.
