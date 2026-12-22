# Architecture overview

auto is a single Rust binary (`src_rust/`, no runtime dependencies) with one shared backbone and a small adapter per agent CLI. People use the UI or one-line commands; everything below exists to keep that simple.

## How a run flows through the code

```
 auto <flow> -p notes.md            auto ui            action.yml
          │                            │                    │
          ▼                            ▼                    ▼
       cli.rs ──► actions.rs ◄──── ui/ (Launch) ◄─── auto run … --report
                       │
          ┌────────────┼──────────────────────────────┐
          ▼            ▼                              ▼
     catalog/      compose.rs                      exec/
  flows, prompts,  flow + options →            units · parallel pool ·
  skills from all  brand-neutral               retries · fallback ·
  folders          AgentRequest(s)             timeout · check · report
                                                      │
                                                      ▼
                                               brands/<agent>/
                                      AgentRequest → args + stdin (Spec)
                                                      │
                                                      ▼
                                         claude · copilot · gemini · codex
                                          (child process, prompt on stdin)
```

## Modules

| Module | Responsibility |
|---|---|
| `config.rs` | `auto.config.json`, defaults, folder lists, finding the auto home (`--home`, `$AUTO_HOME`, nearest `auto.config.json`, `~/.auto`). |
| `settings.rs` | Dotted setting keys (`brands.claude.model`) shared by `auto config` and the UI, so both follow the same rules. |
| `catalog/` | Discovers flows, prompts and skills across all configured folders (first folder wins on duplicate names); front-matter parsing. |
| `compose.rs` | Turns a flow + options into a `Plan`: resolved targets, rendered `{{placeholders}}`, skills preamble, one `AgentRequest` per step. |
| `brands/` | The `Brand` trait and one folder per agent. An adapter only maps an `AgentRequest` to that CLI's flags (`mod.rs`) and native command format (`export.rs`). |
| `exec/` | The engine: splits work into units, runs them on a thread pool, retries with back-off, falls back to other brands, enforces timeouts, runs checks, and builds the `Report`. |
| `usage.rs` | Reads the final message, tokens and cost from each CLI's JSON output. |
| `compare.rs` | Same flow on several agents, each in its own copy of the files; diff stats, checks, anonymised judging. |
| `export.rs` | Writes flows as native commands and skills for each agent. |
| `authoring.rs` | Agents draft flows as JSON proposals; validation, preview, saving; `auto new`; the `auto teach` skill. |
| `ui/` | The terminal UI: `app` (state, keys), `render`/`panes`/`dialogs` (drawing), `runs` (Runs tab, live notes), `wizard` (Run wizard), `chain_builder`, `create` (Create tab), `browser`, `dirs`, `mouse`, `theme` (Aurora palette). It runs flows through the CLI's own path (`FlowArgs` → `actions`). |
| `actions.rs`, `commands.rs` | Thin command handlers that print results. |
| `scan.rs` | Finds installed agent CLIs (PATH plus common install folders, Windows shims). |
| `history.rs` | Records every run in one per-user history folder (`<id>.json`; see the dashboard guide), whichever home it ran in, through `exec::Observer`; a writer thread coalesces updates and sends a heartbeat, so a dead process shows as *interrupted*. |
| `dashboard/` | A std-only HTTP/1.1 server on 127.0.0.1 (Host-checked, read-only, strict CSP) that serves an embedded single-page app and a JSON API over the run history. |
| `timer/` | Timers: a detached `auto timer serve` process per timer runs a flow as child runs (tagged `timer:<id>`) within a count, lifetime, cap and failure limit; records in `<history>/timers/`; never survives a reboot (boot time + process checks). See [Timers](../guides/timers.md). |
| `kat/` | KAT, Kinesin-inspired Agent Transport: a chain link's checked findings (quotes found in their files, re-checked on delivery) passed to the next link's prompt — see [KAT](kat.md). |

## Design decisions

- **Backbone vs. brands.** Everything that doesn't depend on a specific CLI lives in the backbone. Adding an agent means one small folder — see [Adding an agent](adding-an-agent.md).
- **Prompts travel on stdin.** No prompt ever becomes a command-line argument, which avoids Windows `.cmd` quoting limits (npm-installed CLIs) and Linux's per-argument size limit. Claude Code gets skills via `--append-system-prompt-file`; other CLIs get them prepended to the prompt.
- **Agents propose, people approve.** Drafting a flow runs the agent in read-only mode and returns JSON; nothing is written until the user approves the exact files.
- **Complement native formats.** auto keeps one source of truth (flows) and exports to each CLI's own commands and skills instead of asking people to abandon them.
- **Nothing is lost on failure.** Agent failures are recorded in the report (per attempt, with stderr), not thrown away; the command exits non-zero only after reporting.
- **Polling over SSE for the dashboard.** Runs are written by other processes, so the server has to read files anyway; a 2-second poll is simple, stateless and robust, and costs nothing on loopback.
- **Files stay small.** No source file exceeds ~1,000 lines; every module starts with a `//!` doc comment.
