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
| `check` | A shell command that must pass before the next link starts. It sees the handed-over files as `{{files}}` (all of them), `{{path}}` (the first one) and `AUTO_TARGETS` (one per line). Placeholders are inserted safely quoted, as whole arguments or inside quotes of your own (`"{{out}}/index.json"`), so a file name can never run as a command. A placeholder nothing fills is reported before the run (`--dry-run` shows it) and left as written, so a command's own braces, such as docker's `--format '{{.State}}'`, still work. Unlike a flow's own `check`, a failing link check doesn't retry the agent: it breaks the chain there (for retries, put the check in the flow's `check`). |
| `vars` | Variables for this link only. They take precedence over `--var`, so two links can each have their own `out`. Their values are filled in like a flow's own defaults, for this link: `{"out": "{{path}}.review.md"}` names a file next to what the previous link handed over, and `{{cwd}}` is this link's work folder. |
| `brand`, `model` | The agent and model for this link. `--brand` / `--model` on the command line still override them. |
| `dirs` | Extra folders for this link's agent, on top of the chain's. An entry `{"path": "…", "read_only": true}` may only be read. |
| `kat` | This link hands the next one checked findings: `true` or `{"max_bytes": N}`. See [Findings (KAT)](#findings-kat). |

The chain's own `dirs` (folders such as logs that every link may use), `--dir` and `--read-dir` apply to every link, with each agent getting its own flag; relative paths are relative to where you run auto. The chain's own `files` and `vars` are defaults for the whole chain (also when you add links with `--then`), and `max_cost` caps its total spend. A chain variable's `default` is filled in for each link like a flow's own default (`"out": {"default": "{{cwd}}/report.md"}` is in that link's work folder), and its `"path": true` or `"path": false` applies in every link. A value you give with `--var` is used as written, placeholders included: auto warns about one, and stops when it would end up in a path. Each link also keeps its own flow's `max_cost` (see [Cost limits](#cost-limits)). A misspelt link option is an error, never silently ignored.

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
| `s` | Continue the previous link's conversation (`"session": "continue"`), or start a new one again |
| `f` | The link's findings for the next link (`"kat"`): the flow's own setting, on, or off |
| `ctrl+s` | Save: a name, a description, then the exact file to approve |
| `ctrl+r` | Run now, without saving (like `--then`) |

While you build, each link says what it gets from the one before ("gets link 1's outputs: report.md") and what it still needs ("needs a variable `out`"). These are the same checks auto runs before a chain starts, made without running anything. Problems such as a missing flow, too few links, or two links writing the same file are shown under the links.

Saving writes `<name>.json` to your flows folder only after you approve the file it shows. Editing a chain changes only its `description` and `chain`, and keeps everything else in the file as it is (`files`, `vars`, `dirs`, `max_cost`, …).

**Run now** opens the normal Run wizard for the first link, with the whole chain shown in its title, its step bar and its review: pick what it works on, fill in the variables (every link's), and run. A one-off run can't keep a link's own options, so save a chain that has them, then run it from the list. The Review step lists what the chain's check before a run warns about, as `--dry-run` does: a link that can't continue the conversation it asks for, two links writing the same file, and so on.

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
5. **After the last link, the chain's `--check` passes.** It is the chain's final gate, run once on what the last link hands over (its `outputs`, else the files it worked on): `{{path}}` is the first of those files, `{{files}}` all of them, and `AUTO_TARGETS` lists them one per line. Like a link's `check`, it doesn't retry the agent; a failure breaks the chain at the last link, and `auto resume <id> --recheck` checks a fix by hand.

The first failure stops the chain, and later links are *not run*. If the flow itself failed, the link shows as **flow failed**. If the flow ran but its result was refused, the link shows as **handover refused**.

These checks are structural: they prove the work was done and the files are there, not that the content is good. A link's `check` is where quality goes, such as tests, a linter or a schema check.

## Findings (KAT)

A link hands over files. Sometimes the next link also needs to know what this one **found out**: which log line shows the failure, what was ruled out, where to look. Without that, the next agent repeats the investigation. KAT (Kinesin-inspired Agent Transport) passes a short, checked note of findings to the next link, next to the files, never instead of them.

Turn it on for the link that investigates:

```json
{
  "auto": "flow/1",
  "description": "Find why depth frames drift after a camera restart, then fix it",
  "chain": [
    { "flow": "investigate_bug", "kat": true },
    { "flow": "fix_bug", "brand": "codex" }
  ]
}
```

`"kat": true` uses a 12 KB budget; `{"max_bytes": 8000}` sets another (3 KB to 256 KB). The budget is the size of the findings as the next link reads them, auto's own framing included: the producing agent is told how much of it is left for its own words, and what the next link receives never goes over it (a quote whose line changed since shows what it said and says now, shortened when room runs out). Size it to the link: a review of a large change needs more room than a bug hunt (packets trimmed run after run mean the budget is too small for that link). A flow can set `"kat"` itself; a link's own setting wins. The next link needs no setting.

**What happens:**

1. The investigating agent is told to end its reply with a ` ```kat ` block: a summary, **claims** (things it saw, each quoting a file word for word), **hypotheses** (things it suspects, with a way to test them), open questions, where to look first, and what it did not examine.
2. **auto checks it before it travels.** Every quote must really be in its file (auto works out the line numbers itself; slips in copying, such as a wrapped comment without its `#` or an escaped string quoted without its backslashes, are forgiven, and so are a stray backslash, a typed line break, a trailing comma or prose after the JSON in the block). That proves the text is there, not that the agent read it right: a conclusion ("the swap stalled") belongs in a hypothesis, and a quote from a review or earlier findings shows only what that document says. The producing agent is told both. The agent's work folder and every folder it was given count, read-only ones (`--read-dir`) included. A claim whose quote isn't found, whose file is outside those folders, or that cites a file the same link wrote, becomes a hypothesis: never dropped, never passed off as fact. With a folder as the target, "a file the same link wrote" means each file in it whose content changed; in a git repository, files git ignores (build output, test logs) don't count as written, so a log the link produced by running the tests stays citable, with a note. Over the budget, the least important parts are left out, each named (the first three claims outlast everything but open questions: a reviewer's must-fix list is its first claims; after them, the first three hypotheses and where-to-look entries outlast every other claim: they are what gets the next link to act on a lead; when claims are cut, auto warns in the terminal), and the whole packet is kept beside the trimmed one: the next link is told where that file is and may read its folder, so what was cut is a lookup away, not lost. Open questions go last: a dropped question is a decision the next link would make without knowing it was open. A link that was asked for findings and wrote none, or wrote one that is refused, fails that attempt with the reason: its `retries` and fallback get another try, told what was wrong (`"retries": 1` on an investigating link is a good default). When they run out, the chain breaks there, like a missing output file.
3. **auto looks again when the next link starts**, and marks every quote: *fresh*, *holds as of then; N newer lines since* (a log that kept growing), *moved*, *changed* (with what the line says now), or *stale, re-verify*. If the repository has new commits since, it says so.
4. The next link's prompt gets the findings as one fenced block, with the words: citations checked, conclusions not; confirm the claim your plan depends on most; the repository wins.
5. **Findings travel past links that change nothing.** A packet goes to the next link, and on through every link after it that changed none of its files (read-only reviewers, say), so in `investigate → review → fix` the fixer gets both the investigator's and the reviewer's findings, each titled with its link. A packet goes past a link only when auto can tell that link changed nothing: none of its files and, in a git repository, nothing else in the working tree (outside git, only a link with `"autonomy": "plan"` counts). Writing its own declared `outputs` doesn't count as a change, nor do auto's own files (its home and run history, when they are inside the repository). Any other link stops the packets made before it: they could point at lines it just rewrote. Each one is looked at again on delivery anyway.

The packet is saved in the run history (`<chain id>.handover/<link>/kat.json`), so `auto resume` delivers it again, looked at afresh, hours later. A link that stops on its `check` (the link's, or its flow's own) keeps its findings too: put an [approval gate](#waiting-for-a-person) on the investigating link (so a person can answer its open questions first), and after `auto resume <id> --recheck` the next link receives them. If the gate refused a link's findings, a recheck checks the block it wrote again (its `kat.raw.txt`, which you may fix by hand), as the files are now; when no block was kept, the link fails (resume without `--recheck` to run its agent again). To see what a link handed over: `auto kat show <that kat.json>`. To test a packet yourself: `auto kat check <file>` (exit 1 when refused).

**When to turn it on:** when the next link would otherwise re-read what this one read: diagnose then fix, triage logs then act, review then revise. **Leave it off** when the output file already says everything (draft then polish): the file is the whole message.

**Two things auto calls a handover, and one it doesn't:**

| | What moves | Checked against |
|---|---|---|
| Chain handover | The work: files, from one link to the next | The files exist, aren't empty, the link's `check` passes |
| [Agent handover](agent-handover.md) | A whole job, from one agent session to another | Git and running processes |
| KAT findings | What one link learned, next to its files | Every quote, in its file, at handover and again on delivery |

KAT never proves a claim: a quote can be real and still not support what the agent concluded. It doesn't watch running jobs either. How it works, and why it is shaped after a motor protein: [KAT architecture](../architecture/kat.md).

## Continuing the conversation

Each link normally starts a new agent: a clean context, which is why a long chain keeps every agent focused. For a short follow-up, that fresh start is the expensive part: the second agent loads its tools and reads the same code again. `"session": "continue"` lets a link's agent continue the previous link's conversation instead, so it already has what the first agent read:

```json
{
  "chain": [
    "investigate",
    { "flow": "fix", "session": "continue" }
  ]
}
```

The fix link's prompt starts with "Your previous task in this conversation is finished and was checked. Here is a new one", then its own prompt. What auto already told the agent in that conversation, word for word, isn't sent again: the large-file list and the shell-command rules become one line saying they still apply, the failure line a short reminder, and the live-notes explanation and notes it already had are left out. When the earlier link makes KAT findings, the conversation already ends with its `kat` block, so the fix link gets only what auto's check changed in it (claims demoted to hypotheses, evidence left out, quotes that changed since, new commits) instead of the whole packet; the earlier link still writes the block, because that is what auto checks. With Claude Code the link continues a copy of the conversation (`--fork-session`), so the earlier link's own conversation stays as it was; Gemini CLI, Copilot CLI and Codex continue it in place. The handover is checked between the links as always: the files, the link's `check`, and KAT findings if the earlier link makes them.

It continues only when it can do so cheaply, and otherwise the link starts a new conversation and auto says why (before the run in `--dry-run` and the chain's checks, or when the link starts):

- **The same agent and model.** A provider's prompt cache is per model, so a link on another model would pay for the whole conversation again.
- **The same tools.** Links that differ only by `edit` share their tools in a chain already (an investigator that may not edit still loads the edit tools, every edit refused), so an investigate-then-fix pair qualifies. Other differences don't.
- **A conversation to continue.** The previous link ran in this run and its agent's CLI finished its turn. A resumed chain that starts at this link starts a new conversation.

The link keeps the earlier conversation's skills as its system text (so the cache still matches) and gets its own skills, if they differ, at the top of its prompt. Its cost is only what it added: the report charges the earlier link's share once. If the link's agent can't continue after all (a fallback agent takes over, or a retry starts a new conversation), that attempt gets the link's own prompt and skills, and the whole findings packet, as if the option weren't set.

**When to use it:** a short follow-up to work the previous agent just did (investigate then fix, draft then revise). **Leave it off** for a long chain or one with many parts: a fresh context per link is what keeps each agent focused and stops one from running out of room.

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
| `auto resume` | Resume the newest unfinished chain started in this folder (or a folder inside it). A run from another folder is resumed only by its id. |
| `auto resume <id>` | Resume a particular chain run. The start or end of the id is enough. |
| `auto resume <id> --recheck` | You fixed the files by hand: re-check the refused handover without running that link's agent again, then continue. It also takes a link whose agent did its work but that failed its flow's own `check` or its findings (KAT) gate; one whose agent itself failed needs `auto resume <id>`. |
| `auto resume <id> --from 1` | Start again from an earlier link, for example when link 1's output was the real problem. |
| `auto resume <id> --note "…"` | Add an instruction for the link the resume starts at (it's added to the chain's own note). |
| `auto resume <id> --brand codex --max-cost 5` | Change options for the resumed run. Everything else comes from the original run. |
| `auto resume <id> --as-is` | Use the handed-over files exactly as they are now (see below). |

Resuming:

- Runs in the original folder and auto home, with the original options, and with your flows as they are *now*, so a prompt you just fixed is used.
- Reuses the links that already succeeded. They aren't run or paid for again.
- Continues a chain that was stopped while a link ran (Ctrl+C, a closed terminal, a crash) from that link, on what it received (link 1: the `--path` you gave).
- Keeps the chain flow's own settings, such as `"live_notes": false`.
- Gives the broken link exactly what it received the first time. A link that edits in place has usually changed those files before it broke, so auto restores them from a copy it took at handover time (up to 20 MB per link). Your current versions are saved next to the copy first. `--as-is` skips the restore.
- A handed-over **folder** (a whole project) is never copied. If its content changed since the handover, resuming stops and says so; pass `--as-is` to continue on the folder as it is now. (In a git repository, files git ignores, such as build output, don't count as changes.)
- Can't change *what* is resumed: `--path`, `--each`, `--jobs` and `--then` are refused (run the chain again instead). `--dry-run` shows the plan without restoring or running anything.
- Records a new chain run linked to the old one. Each run can be resumed once; resume the newest one, or pass `--again`.

## Waiting for a person

A link's `check` can wait for a person: `"check": "test -f {{path}}/APPROVED"`. The chain breaks there as *broken*, with the work ready to look at. (A flow's own `check` can be the gate too; it retries the agent first if the flow has `retries`.) To approve: `touch <path>/APPROVED && auto resume <id> --recheck`. That runs the check again without paying for the agent, then continues. To reject, change the work or the prompt and run `auto resume <id>`, which runs that link again.

The same gate lets a person settle what an investigating link couldn't. Give the KAT link the gate, read its open questions (`auto kat show` on its `kat.json`, or the run's report), and write the answers into a file the project keeps, such as `DECISIONS.md`: each one with its reason and the line of the design it rests on. Then approve. The next link receives the findings; have its prompt ask it to follow `DECISIONS.md` and to report, per decision, where it followed or deviated. A file in the repository is better than a note for this: it is versioned, later links and reviewers can read it, and KAT can quote it.

## Recipes

More shapes built from links, checks and gates. The short ones (approval gate, setup and cleanup steps, schema checks, waiting on a timer) are in [the agent guide](../../agent_start_here.md#3-compose-most-workflows-are-a-chain-of-flows).

**A reviewer and a fixer.** A link that declares `outputs` hands over only those files, so the fixer after a reviewer receives the review as `{{path}}`. It can still edit any file in the work folder, the code the review names included. Check its work with tests (a link `check`), not `must_edit`: `must_edit` looks only at the files handed over, so a fixer that edited the code would fail it.

- **Blind grading with canaries:** `blind_prep` (cheap model; it runs a script that shuffles the items, replaces their ids with opaque ones, plants known-bad canaries, and keeps the key in a folder the grader isn't given) → `grade` (strong model, no `allow_commands`, `outputs` = the grades file) with `"check": "python3 -I {{skill_dir:grading}}/unblind.py ..."`. The script restores the ids, scores the grades, and exits non-zero if any canary was graded wrong.
- **Spot checks and accuracy history:** a `spot_check` link samples N units of a flow's output into a review file, and a gate waits for the person's right/wrong marks. A final check appends them to an accuracy file per flow (e.g. `accuracy/<flow>.jsonl`), so "can I trust this flow?" has a number.
- **Acceptance against the request** (a gate checks the code, not what was asked for): give the building flow a `check` that runs the build gate, then an independent acceptance flow, and prints its gaps when it fails: `"check": "sh {{skill_dir:tools}}/gate.sh {{path}} && auto accept_change --path {{path}} --model sonnet --max-cost 1 > /dev/null 2>&1 || { cat {{path}}/reviews/acceptance.md; exit 1; }"`. The acceptance flow (a cheap model, its own fresh session) checks the change item by item against the goal, `BRIEF.md` and the design, looks at the screenshots (the build's own check saves them; for a game or UI, under the conditions that matter to it: the season or date, the screen shapes, a slow frame rate), writes `reviews/acceptance.md` with a verdict and specific gaps, and ends with `AUTO_FAILED:` when any gap is left. The builder's retry is told those gaps (the last 2,000 characters of the check's output). For measurable criteria ("no lane straighter than 25 m"), have a link *before* the build write them as tests, and have the builder's check refuse edits to them (`git diff --quiet -- tests/acceptance`), so the builder can't grade itself. The acceptance run is a run of its own: its cost isn't counted against the builder's `--max-cost`, so give it its own.
- **Builders working at the same time:** auto runs one chain link at a time, and `--each` runs one flow per file. To build several parts at once, give each builder its own git worktree (`git worktree add ../wt-ui -b build-ui`, then `auto build --path ../wt-ui`), merge the branches, and run one gate at the end on the merged tree. Don't run them in one tree: a formatter or linter run by one builder rewrites and fails on another's half-finished files, and nothing can tell whose edit broke the gate. (auto can't enforce "you own these paths" either: shell commands such as `cargo fmt` aren't bound by the agents' file permissions.) A shared resource the builders' checks use (game windows, a GPU, a port) is limited in the script that uses it, for example a lock folder taken with `mkdir` and retried, not in every prompt.

## Cost limits

`--max-cost 2.00` (or `"max_cost"` in a flow or chain) caps what one run may spend, in US dollars, as reported by the agent. With no cap, nothing changes.

- Before every paid agent step, auto compares the run's spend so far with the cap. Claude Code is also given what is left of the cap (`--max-budget-usd`), so it stops itself there in the middle of a step; while the run still has money left (or you raise the cap at the prompt), that step goes on in the same conversation, up to three times; a step stopped a fourth time stops the run. With `--jobs N`, each running step is given what is left, so up to N steps can together go over the cap.
- A `check` that starts another auto run (an acceptance reviewer, say) is a run of its own: its cost is in its own record, not counted against this run's cap. Give it its own `--max-cost`.
- In a terminal, reaching the cap pauses and asks you to raise it by the `--raise-cost` amount (default: the cap again), raise it by an amount you type, or stop. Without a terminal (CI, agents, `--json`), the run stops.
- A run stopped by its cap fails with "cost limit reached". A chain stopped that way can be resumed with a higher cap: `auto resume <id> --max-cost 5`.
- For a chain, the cap covers the whole chain: `--max-cost`, else the chain's own `max_cost`, else, when every link's flow has a `max_cost`, their sum. When a link's flow has none, the chain has no cap of its own (that link runs uncapped, as it would on its own).
- Each link also keeps its flow's own `max_cost`, never more than what is left of the chain's cap: in `investigate → fix`, an investigator capped at $0.50 stops at $0.50, and the fix still gets its own $5 (or what is left of the chain's cap, if that is less). What a link spends counts against the chain's cap too.
- A resumed chain counts only what it spends itself.
- With a cap, agent output is shown when each step finishes instead of live, because auto reads the cost from the agent's JSON output.
- **Only Claude Code reports a cost.** Gemini CLI and Codex report tokens without a price, and Copilot CLI and custom agents report nothing, so their steps can't be counted and run uncapped. auto says so before the run, in `--dry-run` and in `auto show`. A report whose cost leaves such steps out says so (`(partial: copilot reports no cost)`; `cost_partial` in the JSON totals), and each step's report names the `model` it asked for.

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
- `id` (also as `chain_id`, its older name);
- `broken_at`, `reason` and `resume`;
- `links`: each link's status, the files it handed over, its problems, and its own flow report.

`--markdown` writes a table of links before each link's report, which makes a good CI job summary.

A broken chain exits with a non-zero status. `auto resume` needs the run history, so on throwaway CI runners re-run the chain, or keep `AUTO_HISTORY_DIR` between jobs.

Not yet supported: `--each` across a chain (run the chain once per file instead), chains inside chains, and exporting a chain as an agent's native command.
