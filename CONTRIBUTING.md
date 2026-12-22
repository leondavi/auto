# Contributing to auto

Thanks for wanting to help. Bug reports, docs fixes, new agent adapters and code changes are all welcome. This page shows how to build auto, run the checks CI runs, and send a change.

New here? Read the [docs index](docs/README.md) and the [architecture overview](docs/architecture/overview.md) first. They are short.

## Build and run

auto is a single Rust binary with no runtime dependencies. You need a stable Rust toolchain ([rustup](https://rustup.rs)).

```bash
./auto --help            # builds target/release/auto when sources changed, then runs it
./scripts/build.sh       # builds the installers for your machine into dist/
```

`./auto` uses this repository as its auto home (its `flows/`, `prompts/`, `skills/` and config). Set `AUTO_HOME` to use another folder.

## Run the same checks CI runs

CI runs these on macOS, Windows and Linux. Run them before you open a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
./scripts/build.sh       # the packaging job (scripts/build.ps1 on Windows)
```

If you work on a Mac or Linux and have the Windows target installed (`rustup target add x86_64-pc-windows-msvc`), also run:

```bash
cargo clippy --target x86_64-pc-windows-msvc --all-targets --locked -- -D warnings
```

Some test modules are unix-only, so code that only they use looks dead on Windows. This catches that before CI does.

CI also runs the GitHub Action (`action.yml`) end to end with a stand-in agent. If you change `action.yml`, read the `action` job in [.github/workflows/ci.yml](.github/workflows/ci.yml) to see what it checks.

## How the code is organised

- **Backbone vs. brands.** Everything that doesn't depend on one agent CLI lives in the backbone. An agent adapter is one small folder under `src_rust/brands/`. See [Adding an agent](docs/architecture/adding-an-agent.md).
- **Files stay small.** No source file goes over about 1,000 lines. Split a module before it gets there.
- **Every module starts with a `//!` doc comment** that says what it is for.
- **Tests live next to the code:** a module's unit tests go in its `tests.rs` (for example `src_rust/timer/tests.rs`), UI tests in `src_rust/ui/*_tests.rs`, and end-to-end tests of the binary in [tests/](tests/).

## Testing auto safely

auto records every run in a per-user history folder and starts real agents. A test must never touch either.

- **Always set `AUTO_HISTORY_DIR` and `--home` to a scratch folder** when a test or a manual try runs the binary. `AUTO_HOME` alone still writes to your real run history.
- **Never run a real agent CLI in a test.** Use a custom brand whose binary is a small shell script that plays the agent. [tests/timers.rs](tests/timers.rs) shows how: it writes the script, points `custom_brands` in a scratch `auto.config.json` at it, and runs auto with `--home` and `AUTO_HISTORY_DIR` set.

## Docs and the changelog

A change people can see needs its docs in the same pull request:

- the guide or reference page under [docs/](docs/README.md) that covers it;
- [agent_start_here.md](agent_start_here.md), if it changes what an agent should do or can run;
- [CHANGELOG.md](CHANGELOG.md), under the next version, in plain words: what changed and why it matters to a user.

Write for a newcomer: short sentences, no jargon you don't explain. Instructions a person sends to a running agent are called **notes**.

## Proposing a feature

auto is a small set of building blocks: flows, chains, checks, KAT findings and timers. Most needs are a recipe of those, not a new feature. Before you propose one, read [section 3 of the agent guide](agent_start_here.md#3-compose-most-workflows-are-a-chain-of-flows) and try to build it from those parts.

If it can't be done, or only with a large workaround, open a [feature request](https://github.com/leondavi/auto/issues/new?template=feature_request.yml). Say what you tried. A new building block is worth adding when a recipe can't do the job; a recipe that works is better written up as docs or an example.

## Sending a pull request

1. Open an issue first for anything bigger than a small fix, so we can agree on the approach.
2. Fork the repository and make a branch from `main`.
3. Keep the change focused. Add or update tests for what you changed.
4. Run the checks above and update the docs and changelog.
5. Open the pull request and fill in the template. CI must pass before it is merged.

Don't commit secrets, tokens, or run reports with private paths in them.

## Code of conduct and security

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md). Found a security problem? Please don't open a public issue: see [SECURITY.md](SECURITY.md).
