# Benchmarks

auto's benchmarks are real agent runs on real tasks. A hidden check, which the agents never see, grades every run. Every run is kept, and bad results sit next to good ones. The KAT benchmark was run again on **auto 0.5.4**, and the context and automation benchmarks on **auto 0.5.3**, all with Claude Code 2.1.353 (661 runs; earlier results stay in each folder for comparison). The work benchmark is from auto 0.4.0 with Claude Code 2.1.319, and the timer benchmark from the 0.5.0 development build with Claude Code 2.1.353. Every way of working got the same narrow tools: read, edit and shell (plus subagents for the subagent way; an investigator or reviewer that only reads gets read only), with no skills and no MCP servers loaded (`--tools`, `--strict-mcp-config`, `--disable-slash-commands`).

| Benchmark | The question | Runs |
|---|---|---|
| [Work](work/README.md) | On everyday research, code and automation work, does auto make the result better? On a long job of many parts, does it keep the main agent's context small? Pre-registered, with an equivalence test. | 330, Claude Haiku at its lowest effort |
| [Context](context/README.md) | On a bug fix, how do one agent, a subagent, an auto chain, a KAT chain and a chain that continues the conversation compare? Does a retry that continues its conversation pay off? | 270 on 0.5.3, Claude Opus at low effort |
| [KAT](kat/README.md) | Do checked findings ([KAT](../architecture/kat.md)) stop the next agent redoing an investigation, without misleading it more often? | 291 on 0.5.4, Claude Haiku and Sonnet |
| [Automation](automation/README.md) | When a batch or a chain breaks partway, what does finishing it cost: `auto resume`, starting over with auto, or a plain Claude Code session? | 100, Claude Haiku at its lowest effort |
| [Timers](timers/README.md) | When work repeats on a clock, who should keep the loop: the agent, its subagents, or an auto [timer](../guides/timers.md)? What does each cost, and does it finish the job? | 60 runs (plus a 5-run pilot), Claude Haiku at its lowest effort |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/benchmark-longjobs-dark.svg">
  <img src="../../assets/benchmark-longjobs-light.svg" alt="Main agent's peak context on a long job, mean of 10 runs. Ten bugs in ten modules: all in one agent 128.1k tokens, subagents 29.8k, auto 24.6k. Twelve contracts against a policy: all in one agent 128.9k, subagents 37.0k, auto 26.5k." width="820">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../assets/benchmark-cost-dark.svg">
  <img src="../../assets/benchmark-cost-light.svg" alt="Cost per run. Bug fixes: one agent $0.079, subagent $0.186, auto chain $0.178, auto with KAT $0.164, auto continued $0.134. Handing off findings: fixer alone $0.037, prose findings $0.041, subagent $0.043, KAT findings $0.033." width="820">
</picture>

## What we found

**Where auto helps**

- **A long job keeps the main agent focused, and the work comes out better.** On two jobs big enough to fill a context (ten bugs in ten modules, twelve contracts against a policy), an agent doing every part itself peaked at about 128k tokens and got full marks in 6 of 20 runs. Handing each part to auto kept it at 25–27k with full marks in 19 of 20, for no more than subagents and about a third of the cost of one agent.
- **Broken work resumes instead of restarting.** When a 12-file batch stopped at its cost cap, or a three-link chain broke at its last link, `auto resume` got back for a tenth of the cost of running the batch again and a fifth of restarting the chain. 78 of 80 recoveries passed; the two misses kept two wrong files that a shape-only check had let through in the broken run.
- **A retry continues where it left off.** With a check that failed the first attempt, retries that continued the conversation cost 23% less than retries that started over (31% on 0.4.0). Both ways passed 15 of 15.
- **A split fix is cheapest when the fixer continues the conversation.** A chain whose fixer carries on from the investigator cost $0.134 a run: 25% less than a chain with a fresh second agent, and 28% less than a subagent.
- **Checked findings save the next agent reading.** With KAT findings the fixer read 43k tokens, about a third less than the 62k it read alone, and it was the cheapest way to hand off an investigation ($0.033 a run).
- **Repeated work is lighter on a timer.** Watching an inbox for 12 minutes, the main agent made 6–9 turns with a timer against 17–31 keeping the loop itself, and re-read about 95k tokens against 314–372k. Mid-session (about 20k tokens of earlier context), the timers were the cheapest way per job ($0.0172 with `--if`, against $0.0183 for the agent's own loop). Over 30 and 60 minutes every agent kept checking on schedule, and with a small, fresh context its own loop stayed the cheapest ($0.006–0.008 per job against $0.010–0.012 for a timer with `--if`).
- **Batching small files pays.** On 40 config files, `--batch 10` cost 57% less than one agent per file, took a third of the time, and got every file right in every run.

**Where it doesn't**

- **Work one agent already does well doesn't get better.** On five everyday tasks, auto's checks, chains and one-agent-per-file runs were equivalent in quality to one agent alone, within ±5 points. Splitting the work cost about twice as much; a check alone cost nothing extra.
- **A small job is cheapest with one agent.** One agent fixed a bug for $0.076 a run. Every split pays for a second agent's start-up.
- **A short loop in a fresh session is cheapest in the agent.** With a small, fresh context and checks every minute, the agent's own loop cost $0.007 per job, against $0.0087 for a timer with `--if`.
- **A planted wrong claim can fool a weak fixer.** A cheap Haiku fixer followed a deliberately misleading KAT packet in 2 of 9 runs on 0.4.0 and on 0.5.3, and the same claim in prose in 1 of 9 on 0.5.4. A strong fixer was never fooled.

## What it means for you

| Your job | Do this |
|---|---|
| A small job one agent can do | Ask your agent, or one flow. Don't split it. |
| A long job of many parts | Hand each part to auto (`--each`, or a chain), and read the reports. |
| Many small files | `--batch`, not one agent per file. |
| Work that must pass a check | Give the flow a `check` and `retries`: a retry continues the conversation. |
| A run that broke partway | `auto resume <id>`. |
| Work that repeats on a clock | A timer (`--every`, with `--if` when a shell check can tell whether there is work), not a loop in your agent's conversation. |
| Investigate, then act | A chain whose fixer continues the conversation (`"session": "continue"`), or `"kat": true` on the investigating link when the findings must travel to another run or agent. Use a fixer strong enough to check what it's told. |
| Any flow | Set `tools` to the least its agent needs. |

## What these benchmarks can't tell you

- **Only Claude models ran,** because only Claude Code is signed in on the benchmark machine. Using a different agent for each step is untested.
- **Running in CI, run history and the dashboard** are features, not benchmarked.
- **The tasks are within reach of one model,** so they show little difference in success rate, except on the long jobs that fill a context.
- **A few runs per task is a lead, not a statistic.** Each benchmark's README lists its own limits.

## How the runs were scheduled

Each benchmark repeated last round's run list, plus its new arms: `auto_continue` in the context benchmark, `auto_batch` in the work benchmark. The context and KAT benchmarks then ran repeats 4–8 again for their headline ways, which is why they have 48 runs per way. Each README says which of its plans were run.

## Run them yourself

Each benchmark folder has its tasks, flows, harness (`run.sh`, POSIX sh and `jq`) and every run's results: [Work](work/README.md#run-it-yourself) · [Context](context/README.md#run-it-yourself) · [KAT](kat/README.md#run-it-yourself) · [Automation](automation/README.md#run-it-yourself) · [Timers](timers/README.md#running-it).
