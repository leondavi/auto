# Chains

A **chain** runs flows one after another. Each flow works on what the previous one produced, and auto checks every handover in between. If a handover is wrong, the chain stops right there. It's reported as *broken at link N*, with the reason, and you can resume it from that link later without paying again for the links that already worked.

```bash
auto draft_report -p notes.md --var out=report.md --then polish_docs --then publish
```

## Why not one big flow?

- **Separate jobs stay separate.** Each flow keeps its own prompt, conventions, agent and checks, and you can still run it on its own.
- **Mix agents.** For example, a cheap model drafts and a strong one reviews.
- **Honest handovers.** A flow can report "ok" and still produce nothing useful. A chain refuses to pass an empty or missing file to the next flow, so the problem is caught there, not three steps later.

If you only want several prompts run in order inside one job, use `"mode": "sequential"` in a single flow instead.

## Saving a chain

A chain is a flow file with a `chain` instead of `prompts`:

```json
{
  "description": "Draft the weekly report, polish it, then publish it",
  "chain": [
    "draft_report",
    { "flow": "polish_docs", "check": "npx markdownlint-cli2 {{files}}" },
    { "flow": "publish", "brand": "codex", "vars": { "channel": "#team" } }
  ],
  "files": ["notes.md"],
  "vars": { "out": { "required": true, "description": "where the report goes" } },
  "max_cost": 3.00
}
```

A chain needs at least two links. To gate a single flow, give it a `check` (or run it with `--check "<command>"`). A failing check fails the run, which triggers retries and fallback.

Run it like any flow: `auto weekly_report --var out=report.md`. It shows up in `auto list`, `auto ui` and the dashboard.

| Link option | What it does |
|---|---|
| `flow` | The flow to run. It can't be a chain itself. |
| `check` | A shell command that must pass before the next link starts. It sees the handed-over files as `{{files}}` (all of them), `{{path}}` (the first one) and `AUTO_TARGETS` (one per line). Placeholders are inserted safely quoted, as whole arguments or inside quotes of your own (`"{{out}}/index.json"`), so a file name can never run as a command. |
| `vars` | Variables for this link only. They take precedence over `--var`, so two links can each have their own `out`. |
| `brand`, `model` | The agent and model for this link. `--brand` / `--model` on the command line still override them. |
| `dirs` | Extra folders for this link's agent, on top of the chain's. An entry `{"path": "…", "read_only": true}` may only be read. |

The chain's own `dirs` (folders such as logs that every link may use), `--dir` and `--read-dir` apply to every link, with each agent getting its own flag; relative paths are relative to where you run auto. The chain's own `files` and `vars` are defaults for the whole chain (also when you add links with `--then`), and `max_cost` caps its total spend. Without a chain cap, the strictest `max_cost` of its links applies. A misspelt link option is an error, never silently ignored.

## From auto ui

You don't need to write the JSON. On the **Flows** tab:

- Press **c** on a flow to start a chain with it. A list of your flows opens: type to filter, enter to add the next link.
- Press **c** on a saved chain to edit it.

In the chain builder:

| Key | What it does |
|---|---|
| `a` / `enter` | Add a flow after the selected link / put another flow in its place |
| `d` | Remove the selected link |
| `K` / `J` (or shift+↑↓) | Move the link up / down |
| `b` / `m` | The link's agent / model |
| `c` | The link's check: a command that must pass before the next link starts |
| `v` | Variables for this link only, e.g. `out=final.md` |
| `ctrl+s` | Save: a name, a description, then the exact file to approve |
| `ctrl+r` | Run now, without saving (like `--then`) |

While you build, each link says what it gets from the one before ("gets link 1's outputs: report.md") and what it still needs ("needs a variable `out`"). These are the same checks auto runs before a chain starts, made without running anything. Problems such as a missing flow, too few links, or two links writing the same file are shown under the links.

Saving writes `<name>.json` to your flows folder only after you approve the file it shows. Editing a chain changes only its `description` and `chain`, and keeps everything else in the file as it is (`files`, `vars`, `dirs`, `max_cost`, …).

**Run now** opens the normal Run wizard for the first link, with the whole chain shown in its title, its step bar and its review: pick what it works on, fill in the variables (every link's), and run. A one-off run can't keep a link's own options, so save a chain that has them, then run it from the list.

## What gets handed over

**Link N+1 works on the files link N declared as `outputs`, or, if it declared none, on the same files link N worked on.**

So a flow that *creates* something should declare `"outputs": ["{{out}}"]`. A flow that *edits in place* should use `"must_edit": true`, and the same files carry on to the next link. `auto show <chain>` and `--dry-run` print the handover of every link, so it never surprises you.

## What auto checks

Before anything runs, auto composes every link against the input it will receive. So a link that can't start fails before earlier links are paid for, for example when it's missing a `--var`, a prompt or a target.

After each link:

1. **The flow succeeded**, including its own `check`, `outputs` and `must_edit` rules, after any retries and fallback.
2. **Every handed-over file exists and isn't empty**, and a handed-over folder isn't empty.
3. **There's something to hand over** when the next link needs input.
4. **The link's `check` passes.**

The first failure stops the chain, and later links are *not run*. If the flow itself failed, the link shows as **flow failed**. If the flow ran but its result was refused, the link shows as **handover refused**.

These checks are structural: they prove the work was done and the files are there, not that the content is good. A link's `check` is where quality goes, such as tests, a linter or a schema check.

## Resuming a broken chain

(A failed flow run can be resumed too, keeping the units that worked: see [Resuming a failed run](resuming.md).)

When a chain breaks, auto prints the command that continues it:

```text
✗ chain weekly_report broken at link 2/3 (polish_docs) · 3m12s · $0.31
  handover check `npx markdownlint-cli2 'report.md'` failed: MD013 line length
  not run: publish

  fix it, then continue from link 2 (link 1 is kept):
    auto resume 20261201-142233-1230001-ab12
```

Fix the cause (usually the broken link's prompt), then:

| Command | What it does |
|---|---|
| `auto resume` | Resume the newest unfinished chain started in this folder. |
| `auto resume <id>` | Resume a particular chain run. The start or end of the id is enough. |
| `auto resume <id> --recheck` | You fixed the files by hand: re-check the refused handover without running that link's agent again, then continue. |
| `auto resume <id> --from 1` | Start again from an earlier link, for example when link 1's output was the real problem. |
| `auto resume <id> --note "…"` | Add an instruction for the links that run again (it's added to the chain's own note). |
| `auto resume <id> --brand codex --max-cost 5` | Change options for the resumed run. Everything else comes from the original run. |
| `auto resume <id> --as-is` | Use the handed-over files exactly as they are now (see below). |

Resuming:

- Runs in the original folder and auto home, with the original options, and with your flows as they are *now*, so a prompt you just fixed is used.
- Reuses the links that already succeeded. They aren't run or paid for again.
- Gives the broken link exactly what it received the first time. A link that edits in place has usually changed those files before it broke, so auto restores them from a copy it took at handover time (up to 20 MB per link). Your current versions are saved next to the copy first. `--as-is` skips the restore.
- Can't change *what* is resumed: `--path`, `--each`, `--jobs` and `--then` are refused (run the chain again instead). `--dry-run` shows the plan without restoring or running anything.
- Records a new chain run linked to the old one. Each run can be resumed once; resume the newest one, or pass `--again`.

## Cost limits

`--max-cost 2.00` (or `"max_cost"` in a flow or chain) caps what one run may spend, in US dollars, as reported by the agent. With no cap, nothing changes.

- Before every paid agent step, auto compares the run's spend so far with the cap. A step that's already running always finishes, so a run can end slightly over the cap.
- In a terminal, reaching the cap pauses and asks you to raise it by the `--raise-cost` amount (default: the cap again), raise it by an amount you type, or stop. Without a terminal (CI, agents, `--json`), the run stops.
- A run stopped by its cap fails with "cost limit reached". A chain stopped that way can be resumed with a higher cap: `auto resume <id> --max-cost 5`.
- For a chain, the cap covers the whole chain. A resumed chain counts only what it spends itself.
- With a cap, agent output is shown when each step finishes instead of live, because auto reads the cost from the agent's JSON output. Agents that don't report cost (most custom ones) can't be counted, and auto says so.

## On the dashboard

Chains appear in **Runs** with a small rail, ●─●─✗─○, and a status: *complete*, *broken at 2/3*, *running* or *interrupted*. Their links are on the chain's page, not mixed into the list; filter by a flow to see that flow's runs inside chains too.

The chain's page shows:

- every link, its agent, time and cost;
- what passed between links, and the check results;
- where it broke: a flow failure on the link, a refused handover on the arrow after it;
- the `auto resume` command to copy;
- how it relates to earlier and later resumes.

Spend is counted once, from the flow runs themselves.

## In reports and CI

`--json` prints a chain report with the same shape as a flow report (`ok`, `totals`), plus:

- `kind: "chain"`;
- `chain_id`;
- `broken_at`, `reason` and `resume`;
- `links`: each link's status, the files it handed over, its problems, and its own flow report.

`--markdown` writes a table of links before each link's report, which makes a good CI job summary.

A broken chain exits with a non-zero status. `auto resume` needs the run history, so on throwaway CI runners re-run the chain, or keep `AUTO_HISTORY_DIR` between jobs.

Not yet supported: `--each` across a chain (run the chain once per file instead), chains inside chains, and exporting a chain as an agent's native command.
