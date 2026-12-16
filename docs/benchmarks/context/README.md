# Context benchmark

**When every agent is Claude Opus at its lowest effort and smallest context window, how do four ways of organising an investigate-then-fix job use that window: how full it gets, how often it has to be compacted, how many iterations the work takes, and how much of what the agents read was what mattered?**

The four ways:

| Arm | What runs | Agents |
|---|---|---|
| `single` | One Claude Code session investigates and fixes. | 1 |
| `subagent` | One Claude Code session hands the investigation to a subagent (its Agent tool, model Opus), then fixes it itself. | 2, one session |
| `auto` | An auto chain: an investigator writes `findings.md`, a second agent reads it and fixes. | 2, two sessions |
| `auto_kat` | The same chain with `"kat": true`: the investigator's findings reach the fixer as a [KAT](../../architecture/kat.md) packet, every quote checked against its file. | 2, two sessions |

## Round on auto 0.3.9 (2026-12-16)

72 runs (6 tasks × 4 ways × 3 repeats), every agent Opus 5.5 at low effort, Claude Code 2.1.319, on auto 0.3.9. Results: [results-039/summary.md](results-039/summary.md).

| Way | Passed | Cost per run | Turns (all agents) | Peak context, any agent | Tokens re-read |
|---|---|---|---|---|---|
| One agent | 16/18 | $0.105 | 6.7 | 13.0k | 78k |
| Subagent | 17/18 | $0.229 | 12.2 | 16.8k | 164k |
| auto chain | 18/18 | $0.263 | 13.7 | 16.8k | 176k |
| auto + KAT | 17/18 | **$0.215** | **10.4** | **14.9k** | **130k** |

- **auto + KAT is the cheapest way to split the job.** It cost $0.014 a run less than Claude Code's subagent, with the fewest turns, the lowest peak and the least re-read of the split ways. One agent alone is still cheapest for a fix this size: splitting adds a second agent's start-up.
- **What the fixer read:** 64k tokens after KAT findings, 93k for the subagent arm's main session after the report, 78k for one agent doing everything.
- **Every failure is on the three-fault task** (`t8_three_faults`), and all miss the same fault: `lib/invoice.awk` prints a refund-only day's negative total as `-2.-50`. The night's logs never hold such a day, so running the pipeline can't show it; only reading the code does. One agent alone saw it and left it ("`invoice.awk` may print it oddly … I didn't change that"). In 5 of 6 KAT chains the investigator named `invoice.awk` in its findings and the fixer fixed it; in the sixth it read the file but didn't name it, and the fixer read only the files it was given. The auto chain without KAT passed all three.
- **Retries** (the extension's 30 retry runs, [results-ext-039/summary.md](results-ext-039/summary.md)): a retry that continues its conversation passed 14 of 15 and its retries cost $0.113 a run, against 15 of 15 and $0.157 for a retry that starts over (28% less; 7.4 turns against 11).

## Extension: retries and investigate, review, fix (2026-12-15)

The engine-fix rerun below couldn't measure two of the fixes: no run needed a retry, and its chains have two links, so no KAT packet ever passed a reviewer. 66 more runs measure both, with the same model, effort and Claude Code version, on auto 0.3.5. Plan: [plan_ext.txt](plan_ext.txt); results: [results-ext/summary.md](results-ext/summary.md), summarised by [summarize_ext.sh](summarize_ext.sh). A pilot of 4 runs is in [results-ext-pilot](results-ext-pilot/summary.md).

### Retries that continue the conversation

Each run reports only one of t8's three complaints (`t8p_orders`, `t8p_discount`, `t8p_refunds`), and the flow's `check` is t8's full hidden check, as an acceptance check would be. So the first attempt fixes what it was told and fails the check, and a retry is told which cases still fail (`"retries": 2`). Every run retried at least once. `retry_resume` continues the failed attempt's conversation (0.3.4's default); `retry_fresh` sets `"retry": "fresh"`. 15 runs each.

| Arm | Passed | Attempts | Cost per run | Retries' cost | Retry turns | Retry tokens written to the cache | Wall |
|---|---|---|---|---|---|---|---|
| retry_fresh | 13/15 | 2.2 | $0.304 | $0.194 | 11.3 | 12.1k | 61 s |
| retry_resume | **15/15** | 2.3 | **$0.248** (−18%) | **$0.120** (−38%) | 6.7 | 5.1k | 51 s |

- **A retry in the conversation costs 38% less**, because it doesn't read the task, the code and the logs again: 6.7 turns against 11.3, and less than half as much written to the prompt cache. Each turn re-reads a longer context, but cache reads cost 0.05 times the input price.
- **Fresh retries undid earlier fixes.** Both failures were a third attempt that started over and broke what the second had fixed: in `t8p_orders` rep 2, attempt 2 fixed the discounts and attempt 3 broke them again; in `t8p_discount` rep 1, attempt 3 broke the refunds attempt 2 had nearly fixed. A retry that remembers what it changed didn't regress once.
- Counting it found a bug, fixed in 0.3.5: Claude Code reports a continued conversation's cost including the conversation it continued, so auto had charged every resumed step for its predecessor too (retries, steps continued after a note, `auto resume --continue`), and could stop at a cost cap early. The costs here are after the fix. The forked transcripts repeat the calls they inherited, so `summarize_ext.sh` counts each API call once per run, by request id.

### KAT packets past a reviewer

`investigate (KAT) → review (KAT, reads only) → fix`, on all six tasks, 3 runs each. `review` is auto 0.3.5: the fixer gets the investigator's packet and the reviewer's. `review_nopass` is the same build with one line changed, packets going to the next link only, as before 0.3.4: the fixer gets the reviewer's packet alone.

| Arm | Passed | Cost per run | Packets the fixer got | Fixer cost | Fixer turns | Fixer's first turn | Fixer tokens re-read |
|---|---|---|---|---|---|---|---|
| review | 18/18 | $0.405 | 2 | $0.088 | 4.9 | 11.6k | 66.2k |
| review_nopass | 18/18 | $0.391 | 1 | $0.075 | 4.8 | 10.5k | 56.2k |

- **Both passed every run, and passing the investigator's packet on cost 4% more.** The second packet adds about 1k tokens to the fixer's prompt, and the fixer re-read 10k more over its run. Most of the difference is t8 (fixer 8.3 turns against 5); on t1 and t5 the arm with both packets was cheaper. Three runs per task: within the noise everywhere but t8.
- **Why it didn't help here:** each reviewer made a packet of its own after reading the investigator's, and carried forward what mattered, so the fixer got the same evidence twice. Passing packets on is for links that don't do that: a reviewer that makes no packet (the fixer used to get nothing at all), or several reviewers each looking at a different part. Neither was measured.
- What this means for a chain: when every link makes its own packet, a link's packet already carries forward the one it received, and passing older packets on adds a little cost.

## Rerun with auto's engine fixes (2026-12-15)

The same 72 runs (6 tasks × 4 arms × 3 repeats), same flows, model, effort and Claude Code version (2.1.319). What changed is auto itself (0.3.4), after [a review of why chains cost more than a subagent](#why-the-chains-cost-more): the shell guidance auto gives a headless agent now says not to read a large file whole; chain links that differ only by `edit` load the same tools, with every edit refused, so the next link reads the shared start of its context from the cache; KAT packets pass through links that change nothing; retries continue the failed attempt's conversation; reports split out cache reads and writes. Results: [results-engine/summary.md](results-engine/summary.md).

| Arm | Passed | Cost per run | Without t6 | Tokens re-read, whole run | Refused tool calls (all runs) |
|---|---|---|---|---|---|
| single | 18/18 → 18/18 | $0.113 → $0.117 | $0.121 → $0.126 | 79k → 80k | 9 → 8 |
| subagent | 16/18 → 17/18 | $0.228 → $0.231 | $0.242 → $0.243 | 168k → 173k | 17 → 11 |
| auto | 18/18 → 18/18 | $0.311 → **$0.277** (−11%) | $0.289 → $0.291 | 197k → 170k | 10 → 9 |
| auto_kat | 18/18 → 18/18 | $0.288 → **$0.235** (−18%) | $0.269 → **$0.248** (−8%) | 152k → 142k | 12 → 8 |

- **The KAT chain now costs what Claude Code's own subagent costs:** $0.235 a run against $0.231, and it passed every run (the subagent arm 17 of 18). Spend for the 72 runs fell from $16.92 to $15.48.
- **Most of it was one task.** On t6 every chain investigator had read the whole 46 KB log in one call (6 of 6 runs), writing about 24k tokens to the cache. With the new line in the guidance none did, and t6 cost about half as much ($0.417 → $0.208 for the prose chain, $0.381 → $0.170 for KAT). The subagent never had that problem: it doesn't get auto's guidance.
- **The rest is the shared tool definitions.** The KAT fixer's first call now reads 7.5k tokens from the cache (was 5.8k) and writes 2.9k (was 4.6k): the investigator wrote that start of the context, and the fixer no longer writes it again. Without t6, the KAT chain cost 8% less; the prose chain, whose links already loaded the same tools, didn't change. No investigator tried an edit it would be refused.
- **What the benchmark didn't exercise:** no run needed a retry, so continuing a retry in its conversation wasn't measured here, and neither were KAT packets passing through reviewers (these chains have two links). One agent alone is still the cheapest way to fix a bug this size.

### Why the chains cost more

Every call's cost was recomputed from its transcript (they match auto's reports to the cent). The gap between the chains and the subagent arm was cache **writes**, not tokens re-read: Opus 5.5 charges $8 per million tokens for a 1-hour cache write and $0.20 for a read, so re-reading 20k fewer tokens saved the KAT chain $0.004, while one whole-log read cost about $0.19. Before these fixes, about half of the KAT chain's gap was t6's log, and about $0.03 a run was the cache lifetime: every `claude -p` session writes its cache for an hour, Claude Code's subagents for 5 minutes ($5 per million). auto leaves that to the flow (`"extra_args": ["--settings", "{\"promptCacheTtl\":\"5m\"}"]` or `CLAUDE_CODE_PROMPT_CACHE_TTL=5m`); it wasn't changed here, so all four arms are measured as before.

## Rerun with least-privilege tools (2026-12-13)

The same 72 runs (6 tasks × 4 arms × 3 repeats), same model, effort, Claude Code version (2.1.319) and tasks. One change in the flows: each sets [`tools`](../../technical/flow-format.md) to the least its agent needs. A fixer gets `["read", "edit", "shell"]`, the KAT investigator `["read", "shell"]`, the subagent arm adds `"agents"`. Claude Code then loads only those tools, and none of its own installed skills or MCP servers. The auto build also has the clearer headless-shell guidance from the same change. Results: [results-tools/summary.md](results-tools/summary.md). The tables further down are the first run, with every tool loaded.

| Arm | Passed | Cost per run | Fixer's first turn | Fixer peak | Tokens re-read, whole run | Refused tool calls (all runs) |
|---|---|---|---|---|---|---|
| single | 16/18 → **18/18** | $0.196 → **$0.113** (−42%) | 22.0k → 9.2k | 28.4k → 14.1k | 159k → 79k | 27 → 9 |
| subagent | 16/18 → 16/18 | $0.345 → **$0.228** (−34%) | 22.2k → 11.7k | 28.8k → 15.7k | 292k → 168k | 49 → 17 |
| auto | 16/18 → **18/18** | $0.438 → **$0.311** (−29%) | 22.2k → 9.4k | 28.4k → 14.2k | 366k → 197k | 54 → 10 |
| auto_kat | 18/18 → 18/18 | $0.373 → **$0.288** (−23%) | 23.2k → 10.4k | 27.6k → 13.1k | 270k → 152k | 33 → 12 |

- **Every agent starts about 13k tokens lighter.** Claude Code's own starting point fell from about 22k to about 9k. The tools it no longer loads were described in its context on every turn, and every turn re-sends the context, so the tokens re-read over a run roughly halved. Spend for the 72 runs fell from $24.32 to $16.92 (−30%).
- **Fewer refusals, and more passes.** Refused tool calls fell from 163 to 48. With `read` the agent has Claude Code's `Grep` and `Glob` tools, which the default set in this Claude Code version doesn't load, so it no longer pipes `grep` and `awk` through a shell that refuses them. The long task, t8, passed 3 of 3 for one agent and for both chains (before: 1 of 3, 1 of 3, 3 of 3); the subagent arm still passed 1 of 3. Three runs per arm is too few to call the pass rates a difference, but nothing got worse.
- **What it cost:** slightly more tool calls (the fixer alone: 6.4 → 8.9, `Grep` and `Read` calls in place of shell pipelines) and a few seconds of wall time (one agent: 17 s → 20 s).
- **The ranking didn't change.** One agent alone is still the cheapest, and the KAT chain is still the cheapest of the two-agent ways and the leanest fixer.

## The short answer (first run, every tool loaded)

72 runs (6 tasks × 4 arms × 3 repeats), every agent Opus 5.5 at low effort with auto-compaction at 100k tokens, plus 6 replication runs. $24.32 of agent spend for the main runs.

- **The context window was never the constraint.** In 78 runs, no agent's context went past 36.8k tokens, and there was not one compaction (full or micro). About 22k of every context is Claude Code's own starting point (system prompt, tools, the task) before the agent reads anything; the work itself added 4–15k. Opus at low effort reads with `grep` and `awk` and doesn't page through logs, even the 920 KB of logs in the two new tasks. So, for bug-fixing tasks of this size, splitting the work across agents to save context buys nothing: there was no pressure to relieve.
- **One agent alone was the cheapest and fastest**: $0.20 and 17 s a run, 6 turns. Every split costs more turns and money. The subagent took 12 turns at $0.35, the auto chain with prose 13 turns at $0.44, and the auto chain with KAT 10 turns at $0.37. All four passed every task except the long one.
- **On the long task, KAT was the only arm that kept passing**: 3 of 3, then 2 of 3 on replication (5 of 6), against 1 of 3 for one agent, 1 of 3 for the subagent and 1 of 6 for the prose chain. Every failure was the same miss: refunds were let through, but nobody made the invoice print a negative total correctly. The investigators had usually seen it. Prose findings named it in 6 of 6 runs, but hedged ("unlikely for real totals", "only matters if a day's net total is negative"), and the fixer acted on it once. KAT packets named it in 5 of 6, as a hypothesis with a `next_focus` entry pointing at the file, and the fixer acted on it all 5 times. The one packet that left it out failed. One task, so a lead, not a proof (one-sided Fisher exact test on 5/6 against 3/12, p ≈ 0.03).
- **Among the two-agent ways, KAT was the leanest**: fewest turns (10.2 against 12.2 for the subagent and 13.4 for prose), the fixer with the smallest context growth (4.4k), and the fewest tokens re-read by the fixer (147k against 159k alone, 162k prose, 182k subagent). The KAT investigator was also shorter than the prose one (4.6 turns against 7.4), because it writes its findings into its reply instead of composing and saving a file.
- **auto reported four correct fixes as failures**, and it was a fault in auto. Each agent fixed the code (the hidden check passed), but its own test command was refused in the headless run. So it ended with `AUTO_FAILED`, as auto's instructions told it to when "a required step failed": two chains broke at their last link, and a subagent run was marked failed. Fixed: the instruction now says that work the agent couldn't test itself is not a failure, since testing is what a flow's `check` is for (below).

## Results

Tables for every task and run: [results/summary.md](results/summary.md). "Passed" is the hidden check. "Turns" are API calls summed over every agent of a run. "Growth" is peak context minus the first call's context.

### By arm, all six tasks

| Arm | Passed | Cost per run | Wall | Turns | Compactions | Peak context (range) | Growth | Tokens re-read | Focus |
|---|---|---|---|---|---|---|---|---|---|
| single | 16/18 | $0.196 | 17 s | 6.0 | 0 | 28.4k (26.6k–31.5k) | 6.4k | 159k | 76% |
| subagent | 16/18 | $0.345 | 41 s | 12.2 | 0 | 28.8k (26.8k–33.1k) | 7.3k | 292k | 63% |
| auto | 16/18 | $0.438 | 49 s | 13.4 | 0 | 31.1k (28.0k–36.8k) | 8.8k | 366k | 75% |
| auto_kat | **18/18** | $0.373 | 39 s | 10.2 | 0 | 28.7k (26.7k–32.6k) | 5.8k | 270k | 73% |

### The agent that made the fix

| Arm | Turns | First turn | Peak | Growth | Context at first edit | Handover it read | Tokens re-read | Tool calls | Focus |
|---|---|---|---|---|---|---|---|---|---|
| single | 6.0 | 22.0k | 28.4k | 6.4k | 27.3k | none | 159k | 6.4 | 76% |
| subagent | 6.8 | 22.2k | 28.8k | 6.6k | 26.9k | 3.1k chars (the report) | 182k | 8.0 | 70% |
| auto | 6.1 | 22.2k | 28.4k | 6.2k | 27.1k | 3.8k chars (`findings.md`) | 162k | 6.8 | 81% |
| auto_kat | 5.6 | 23.2k | 27.6k | **4.4k** | 26.2k | in the prompt | **147k** | 6.4 | 80% |

The KAT fixer starts about 1k tokens higher, because the packet is in its prompt, and grows least from there. The handover columns count a findings file or a subagent's report the fixer read, and leave it out of "focus". A KAT packet arrives in the prompt, not through a tool, so counting the others would have penalised them for the same information.

### The long task (`t8_three_faults`)

| Arm | Passed (main) | Replication | Fixer turns | Cost per run | What the failures missed |
|---|---|---|---|---|---|
| single | 1/3 | – | 7.7 | $0.249 | negative invoice totals (2 of 2) |
| subagent | 1/3 | – | 8.0 | $0.431 | negative invoice totals (2 of 2) |
| auto | 1/3 | 0/3 | 9.3 | $0.552 | negative invoice totals (5 of 5) |
| auto_kat | **3/3** | **2/3** | 8.3 | $0.503 | negative invoice totals (1 of 1) |

The other two faults (the dedupe key, the discount table's capital letter) were found and fixed in every run of every arm. The replication used the reworded `AUTO_FAILED` instruction; nothing else changed.

### Where splitting didn't help

| Case | What happened |
|---|---|
| Every task but t8 | All four arms passed 3 of 3. The split arms cost 1.5–2.6 times as much as one agent, and took 1.9–4 times as long. |
| Investigation | The subagent and the KAT investigator read about the same (110k and 123k tokens re-read), and both less than the prose investigator (205k). Once the work is split, the extra cost is the second agent's own starting context, about 22k tokens a turn, not anything it reads. |
| Focus | The fixer's focus was about the same in every arm (70–81%). A handover didn't stop the fixer from re-reading the code it was about to change, nor should it. |

## What this benchmark can't tell

- **Context pressure.** None arose. These tasks are what one engineer fixes in an afternoon, and Opus at low effort solves them in 4–8 turns. What happens when a job does fill 100k tokens (a long migration, a large refactor, hours of work) was not measured. The method here ([measure.sh](measure.sh)) is ready for such tasks.
- **Effort and size.** Only Opus at low effort. A higher effort reads more and thinks longer, and the KAT benchmark's Sonnet fixer working alone re-read 142k tokens. Both could change the picture.
- **The subagent's settings.** Claude Code chooses a subagent's effort and compaction setting; the transcript confirms the model (Opus every time), nothing else.
- **Size.** 3 runs per task and arm (6 on t8 for the chains). The t8 difference is the only success-rate difference, on one task.

## Field notes on auto

The benchmark ran on auto itself, so it doubled as a field test, as the KAT benchmark did:

- **Fixed: an untested fix was reported as a failure.** auto ends every prompt with how to fail a step honestly: "If you could not complete the task (missing input, impossible request, a required step failed), end your reply with `AUTO_FAILED: <short reason>`". In 4 of 72 runs the agent had made the right fix, tried to test it with a command the headless run refused (a `/tmp` file, a pipe into `awk`), and failed the step: "fix applied but not tested". The instruction now adds: "If you did the work but could not test it yourself (for example, a command was refused), don't add that line: say in your reply what you could not test." Testing the result is what a flow's `check` is for. Six replication runs on the task where it happened most (2 of 6 before) had no such failure. But none of those agents said it couldn't test either, so they don't show whether the new wording works, only that it didn't break anything.
- **Improved: `must_edit` says what it checked.** The pilot's prose chain failed with "no target file was changed" right after its fixer had fixed the code. That was correct behaviour. The investigator declared `outputs: ["findings.md"]`, so the chain gave the fixer `findings.md` as its target (as documented). But the message didn't say so. It now reads "no target file was changed (checked: findings.md)". The benchmark's prose chain hands the folder over instead, with a `check` that `findings.md` was written.
- **No other auto or KAT problems.** All 18 KAT packets were accepted by the gate, none trimmed, none refused, and none needed a retry. No run needed `must_edit`'s retry. No run was stopped by the cost cap or a usage limit.

## Design

### Agents

Every agent is `claude-opus-5-5` at `--effort low`, with Claude Code's auto-compaction at its smallest setting, `--autocompact 100000` (the CLI accepts 100k to 1M; the model's own window is 1M). [auto.config.json](auto.config.json) passes these to every `claude` call auto makes, so all four arms, both chain links and the main session of the subagent arm run the same way. The subagent arm's prompt asks for an Opus subagent; each subagent's transcript metadata confirms the model it got (`picked` in `agents.jsonl`). A subagent's effort and compaction setting are Claude Code's to choose and aren't recorded; this is the one setting the harness can't pin.

All four arms are started by auto (`--json`), so they share the same prompt, permissions, allowed commands (`sh bin/*`, `sh lib/*`, `awk *`) and timeout. `single` and `subagent` are one-step flows: auto just runs `claude -p` once. Every flow that fixes sets `"must_edit": true`, so a fixer that changes nothing fails and is retried once with the reason.

### Tasks

Six small repositories, each with a problem report and a hidden check the agents never see. A run passes when the check passes.

| Task | Size of the evidence | What it asks |
|---|---|---|
| `t3_elsewhere` | 1 KB log | Dates rejected; the log points at one file, the fix belongs in another. The control: no context pressure. |
| `t6_timezone` | 142 KB log | A store's daily total is wrong; finance blames rounding, the cause is an ignored time zone. |
| `t1_needle` | 202 KB log | A ledger total is low; the evidence is a few lines in the log. |
| `t5_throttle` | 268 KB log | Clients are throttled; ops blames the limiter, the cause is a client-id helper. |
| `t7_invoice` (new) | 920 KB in three logs | Orders vanish from invoices; ops blames 600 queue timeouts. The cause is a dedupe key that merges distinct orders. The evidence is 6 lines among 620 legitimate "dropped" lines. |
| `t8_three_faults` (new) | 930 KB in three logs | Three complaints in one report (a lost order, a discount not applied, refunds missing): four files to fix, the longest job here. Built to make the work take more turns and the context grow. |

t1, t3, t5 and t6 are the [KAT benchmark](../kat/README.md)'s tasks, used as they are. t7 and t8 are new: [tasks/](tasks/) holds their repositories, hidden checks and the scripts that generated their logs. Each check was confirmed to fail on the original code, to fail on the tempting wrong fixes (removing the dedupe, raising the timeout, fixing one fault of three), and to pass on a correct fix.

### What is measured

Everything comes from Claude Code's own transcripts, one per agent (subagents included), read after the run by [measure.sh](measure.sh); auto never reads transcripts. One API call is one *turn*.

| Metric | Meaning |
|---|---|
| Turns | API calls the agent made: its iterations. Summed over all agents for a run. |
| Peak context | The largest context a single call carried: input + cache read + cache write tokens. Auto-compaction fires when this nears 100k. |
| Context at first edit | How full the fixer's context was when it started changing code: how much it loaded before acting. |
| Tokens re-read | Every call's context added up. Each turn re-sends the whole conversation, so this is what the agents processed in total (mostly cache reads) and grows with turns × context. |
| Compactions | `compact_boundary` events (the whole context summarised), and `microcompact_boundary` events (old tool output cleared), counted separately. |
| Focus | Of the tool output that entered an agent's context, the share from calls that touched a relevant path: the file(s) at fault and the log that shows it ([relevant/](relevant/)). A rough measure of how much of what it read mattered. |
| Repeat reads, log calls | Read calls on a file already read; calls whose input names something under `logs/`. |
| Cost, wall time, passed | From auto's report, the clock, and the hidden check. |

Per run the summary reports the whole run (all agents), the agent that made the fix (the only one, the main session, or chain link 2), and the agent that investigated for it (the subagent, or chain link 1).

### Procedure

72 runs: 6 tasks × 4 arms × 3 repeats, 4 at a time, interleaved (repeat 1 of every task and arm, then repeat 2, then 3) so that a slow period or a rate limit doesn't fall on one arm. Each run copies the task into a fresh git repository outside the checkout. A pilot of 4 runs (t7, every arm) checked the measurements and found a mistake in the `auto` arm's flow (see the field notes); its runs were discarded. After the main runs, the two chain arms ran 3 more times each on t8 with the reworded `AUTO_FAILED` instruction ([results/replication/](results/replication/)).

auto 0.3.1 (with the two changes in the field notes), Claude Code 2.1.319, `claude-opus-5-5`, on 2026-12-05.

## Run it yourself

```sh
cargo build --release                         # from the repository root
sh docs/benchmarks/context/run.sh             # plan.txt, 3 at a time
sh docs/benchmarks/context/run.sh plan.txt 4  # 4 at a time
sh docs/benchmarks/context/run.sh one t7_invoice auto_kat 1
sh docs/benchmarks/context/summarize.sh       # results/runs.jsonl and results/summary.md
```

You need Claude Code signed in and `jq`. `CTX_BENCH_CAP` sets `--max-cost` per run (default $5), `CTX_BENCH_WORK` the scratch folder, `CTX_BENCH_RESULTS` the results folder (default `results`; the rerun used `results-tools`, then `sh summarize.sh results-tools`). The flows now set `tools`; the first run's flows are the same without it (commit `adb7ae5`). Each run's folder in `results/runs/` keeps auto's report, the diff, the check's output, the KAT packet or `findings.md`, and `agents.jsonl` with the measurements above. The harness also copies every agent's Claude Code transcript there (`*.transcript.jsonl`, about 33 MB for this benchmark). They aren't committed, but `sh remeasure.sh` measures a results folder again from them after a change to `measure.sh`.
