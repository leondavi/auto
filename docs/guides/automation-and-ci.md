# Automation and CI

One short command can drive a long route: many files, several passes, retries, a fallback agent, and a check at the end.

## Many files

```bash
auto polish_docs --path 'docs/**/*.md' --each --jobs 4
```

- `--each` runs the flow once per file (instead of once for all files).
- `--batch N` is `--each` with up to N files per agent instead of one. Each agent costs its start-up (its tools, its instructions, reading the task), so for many small files a group per agent costs less: on 40 config files, ten to an agent. The flow must name its files with `{{files}}` (and check them all), not `{{path}}`, or auto refuses to start.
- `--jobs 4` runs four at a time. Output is collected and printed per file, so it never interleaves.

## When things go wrong

```bash
auto polish_docs -p 'docs/**/*.md' --each -j 4 --retries 2 --fallback codex,gemini --timeout 600
```

| Option | What happens |
|---|---|
| `--retries 2` | A failed run is retried twice, waiting 1 s, then 2 s (doubling, at most 30 s). Each retry, and the fallback agent, is told what went wrong (the failing check's output, a missing output, an untouched target or the agent's own reason), so it fixes the problem instead of redoing everything blind. A retry by the same agent goes back into the failed attempt's conversation (Claude Code in a copy of it; Gemini CLI, Copilot CLI and Codex continue it), sent only what went wrong, so it doesn't pay to read the task and the code again. A fallback agent, a custom agent, or an agent whose CLI crashed or timed out starts fresh; `"retry": "fresh"` in a flow always starts fresh. |
| `--fallback codex,gemini` | If your main agent still fails — or isn't installed — the next one takes over. |
| `--timeout 600` | An agent step that runs longer than 600 s is stopped and counts as failed. |
| `--check "npm test"` | After the agent finishes, this command must succeed, or the run counts as failed (and is retried / handed to the fallback). It runs in addition to the flow's own `check`, if it has one: both must pass. When it fails, its output is shown in the terminal right away. |

The check runs in the flow's work folder and gets `AUTO_FLOW`, `AUTO_TARGETS`, `AUTO_HOME` and every flow variable as `AUTO_VAR_<NAME>`. A flow whose output is a new file can therefore check it: `"check": "python3 {{skill_dir:deck-style}}/check.py \"$AUTO_VAR_OUT\""`.

With `--each -j N`, several agents edit files at the same time, so scope the check to the unit's own files: auto sets `$AUTO_TARGETS` (newline-separated) and `$AUTO_FLOW`. For example `--check 'npx markdownlint-cli2 "$AUTO_TARGETS"'` rather than linting the whole folder, which could fail on another unit's half-finished edit.

Flows can carry these defaults themselves (`retries`, `fallback`, `timeout`, `check` — see the [flow format](../technical/flow-format.md)); command-line options win.

## Machine-readable results

| Option | Output |
|---|---|
| `--json` | A JSON report on stdout (agent output is captured, not streamed). Without it, a run whose stdout isn't a terminal (a pipe, a script, CI) is captured too: each unit's final message is printed when it finishes. |
| `--report report.json` | The same report, written to a file. |
| `--markdown summary.md` | A Markdown table appended to a file — perfect for `$GITHUB_STEP_SUMMARY`. |

Reports include each unit's agent, attempts, time, the agent's final message, and **tokens and cost** when the agent CLI reports them (Claude Code, Gemini CLI and Codex do). The schema is in [Reports](../technical/reports.md). auto exits with a non-zero status when any unit fails.

## Again and again: timers

```bash
auto triage_new --every 15m --times 32 --for 8h --max-cost 3 --retries 1 --if 'sh tools/pending.sh'
```

`--every` turns a run into a [timer](timers.md): auto runs the flow, waits, and runs it again, with no agent waiting in between. A timer always has a count (`--times`, default 1, at most 100), a lifetime (`--for`, at most 24h), one `--max-cost` for all its runs, and it stops after failed runs in a row (`--max-failures`, default 2). `--if CMD` skips a tick unless the command passes, so a quiet hour costs a shell command, not an agent; `--until CMD` ends the timer early. Each run is an ordinary run with the options above (`--retries`, `--fallback`, `--check`, `--each`…), recorded and resumable. Watch or hold timers with `auto timer status`, `pause`, `resume` and `stop`.

A timer is a background process on the computer that started it, and it ends when that computer restarts. A CI job's machine goes away when the job ends, so in CI use the workflow's own schedule (`on: schedule`) instead.

## GitHub Actions

```yaml
name: Docs polish
on: workflow_dispatch

jobs:
  polish:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: leondavi/auto@v0.5.3
        with:
          flow: polish_docs
          paths: docs/**/*.md
          each: true
          jobs: 4
          retries: 1
          fallback: codex
          install-agents: claude,codex
        env:
          ANTHROPIC_API_KEY: ${{ secrets.ANTHROPIC_API_KEY }}
          OPENAI_API_KEY: ${{ secrets.OPENAI_API_KEY }}
      - uses: peter-evans/create-pull-request@v7   # optional: propose the edits as a PR
```

The action installs auto (and the agent CLIs you list), runs the flow from your repository's `flows/` folder, writes a results table to the job summary, and exposes `ok` and `report` outputs. All inputs are listed at the top of [`action.yml`](../../action.yml). It runs on Linux and macOS runners, not Windows. The auto it installs is the version you pin the action to (`@v0.5.3` installs auto v0.5.3, checked against the release's `SHA256SUMS`); set `auto-version: latest` for the newest release instead.
