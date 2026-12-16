# Review: why auto costs more than a subagent, what to improve, and whether to build a cache

2026-12-15. Three independent read-only reviewers, working from the context benchmark's least-privilege rerun (`docs/benchmarks/context/results-tools/`, 72 runs) and the source. No agents or benchmarks were run. Costs were recomputed from the per-call `usage` in every transcript and match `report.json` on all 72 runs.

## 1. Why auto costs more than the subagent arm

Cost per run: single $0.113, subagent $0.228, auto_kat $0.288, auto $0.311.

**The gap is cache writes, not tokens re-read.** Opus 5.5 prices per million tokens: input $4, 5-minute cache write $5, 1-hour cache write $8, cache read $0.20, output $20. auto costs $0.082 a run more than subagent:

| Category | Share of the gap |
|---|---|
| Cache writes | +$0.055 (67%) |
| Output | +$0.022 (27%) |
| Re-reads | +$0.005 (6%) |

auto_kat re-reads 20k fewer tokens than subagent and saves only $0.004 for it. Optimising the "tokens re-read" metric barely moves cost.

**Ranked causes**

| # | Cause | Extra cost per run vs subagent | Evidence |
|---|---|---|---|
| 1 | Whole-log `Read` on t6 | ~$0.040 (about half of auto's gap, 58% of auto_kat's) | All 6 auto/auto_kat t6 investigators read the whole 46 KB `logs/report.log`. That one call wrote 24.3k tokens of cache. No subagent read it whole. Likely trigger (inferred): the shell note rewritten in 8c49944 steers agents to file tools, and the subagent never sees that note. |
| 2 | Cache TTL | ~$0.027 | Every `claude -p` link writes at the 1-hour TTL ($8/M). Claude Code's subagents write at 5 minutes ($5/M). Calls within a link are seconds apart, so the hour buys nothing. |
| 3 | Extra turn after writing `findings.md` (auto only) | ~$0.029 | The prose investigator writes the file, then makes another call to write a summary nobody reads. |
| 4 | Different `--tools` per link (auto_kat only) | ~$0.013 | Tools come first in the cached prefix, so the fixer can't reuse the investigator's per-run prompt and writes ~1.7k tokens again. The cause is inferred, but it fits the numbers. |

**Ruled out**
- **Paying for a fresh starting context:** the auto fixer reads most of its starting context from cache. It is about $0.02 cheaper than the subagent arm's main session.
- **Text auto adds to prompts:** about 0.5k tokens, identical across links, roughly $0.004 per link.
- **Other run effects:** retries (none happened), refused calls (the subagent arm had the most), wall time.

**What's left once the outliers are removed.** Leave out t6 and price both arms at the same TTL, and auto is +$0.019 a run over subagent; auto_kat is −$0.002.

## 2. Improvements, ranked

### Quick wins

1. **5-minute TTL for Claude links** (recipe or small primitive).
   - How: set `CLAUDE_CODE_PROMPT_CACHE_TTL=5m`, or pass `--settings '{"promptCacheTtl":"5m"}'` through `extra_args`.
   - Predicted cost per run: auto $0.311 → $0.247 (−20%); auto_kat $0.288 → $0.222 (−23%), which would be cheaper than subagent today.
   - Risk: a link that sits idle for more than 5 minutes (a long build or test) pays to write its context again. The estimate is that 5m stays cheaper until about 0.4 expiries per session.
   - Optional primitive: an `env` field on `Spec` (`src_rust/brands/mod.rs:97`), set in `brands/claude/mod.rs` `build()`.
2. **Large-file guidance in the shell note** (`src_rust/compose.rs:1101`, primitive bug fix).
   - Add: "for logs and data, use Grep or Read with offset/limit; never read a large file whole".
   - Removes cause 1.
3. **Don't send the shell rules to agents with no shell** (primitive bug).
   - `shell_rules` (`compose.rs:1057`) ignores `tools`, so a link with no shell still gets the guidance.
   - That is about 180 tokens on every turn, and it contradicts the agent's actual tools.
4. **Prose handoff: one-line reply** (recipe).
   - End `write_findings` with "after writing findings.md, reply in one line", or use the final reply as the handoff, as KAT does.
   - Removes cause 3.
5. **Same `--tools` across a chain's links** (primitive, `brands/claude/mod.rs:93-97`).
   - Restrict each link through `--disallowedTools` or permissions instead, so the cached prefix stays shared.
6. **Report cache read and cache write tokens separately** (primitive, observability).
   - `usage.rs:68` adds both into `input_tokens`, so auto's own reports can't show the costliest category.
7. **Cheaper investigator model** (recipe).
   - The investigator is about half of a chain's cost. In the KAT benchmark, a Sonnet/Haiku investigator with a strong fixer was the cheapest arm.
   - Add it as an arm in the next rerun.
8. **Hard budget within a step** (primitive).
   - When `--max-cost` is set, pass `--max-budget-usd <cap − spent>`.
   - Today a step that has started always runs to the end (`budget.rs:5-6`).

### Bigger bets

9. **Retry inside the same conversation** (extends existing code).
   - A failed `check` or `must_edit` retry starts a fresh session (`exec/mod.rs:505-524`). Only the retry after a rejected KAT packet resumes the conversation.
   - Forking the conversation (`--resume <id> --fork-session`) instead would keep what was already tried and reuse the warm cache.
10. **KAT packets through read-only links.**
    - `deliver_to = producer+1` (`kat/mod.rs:83`) means that in a chain of N reviewers, only the last reviewer's packet reaches the fixer.
    - Fix: let packets pass through links that changed nothing, or add `"kat": {"collect": true}`. Either saves a consolidating session.
11. **Quality on multi-fault tasks.**
    - When `fit()` trims a packet, keep `hypotheses` and `next_focus` (the t8 evidence says those made fixers act) until claims have been cut (`gate.rs:383-410`).
    - When the 20-item list cap drops items, name them (`packet.rs:206-213`).
    - Ask the fixer to settle every hypothesis.
12. **`"mode": "conversation"` for sequential steps** (new primitive value). Hold until the `combined`-mode recipe is shown to fall short.
13. **Measure a real repository.** The benchmarks ran in fresh temp repos with no CLAUDE.md or auto-memory. In real projects every link probably starts heavier. Measure that before deciding anything.

## 3. Cache feature

**Verdict: don't build a cache layer now.** The only cache change worth making is the TTL recipe in item 1.

| Idea | Verdict | Why |
|---|---|---|
| Prompt-cache TTL control | **Do (recipe)** | −20–23% per chain run, by arithmetic from the transcripts. |
| Fork the previous link's session for chains | Reject | Different tools mean the cached prefix misses entirely. With identical tools, it adds more re-read cost than it saves, and doubles the fixer's context, which defeats auto's isolation. Forking is right only for retries of the same step (item 9). |
| Warm "primer" session | Reject | Link 1 already reads the shared ~5.8k system+tools prefix from cache in 71 of 72 runs. |
| Step memoization (`"memo": true`) | Later, opt-in | The building blocks exist: `tree::fingerprint`, `FileStamp`, handover snapshots, `kat/fresh.rs`, `resume --from N --as-is`. Hits would be rare for fixing chains. First log a key per link in history and count repeats. |
| Bounded local cache (64 MB default, 1 GB ceiling) | Not now | See below. |
| Agent-controlled ordering (pin, hot/cold, priority) | No | LRU plus pin is enough. History's count-based pruning already is that policy. |

### The bounded cache layer

**Size is not the constraint.** The benchmark's history for 72 runs is 888 KB, about 12 KB a run. History is capped at 500 records (about 6 MB), and KAT packets are clamped to 256 KB. 64 MB holds about 5,000 runs.

**Agent use, net of overhead, per auto run**

| Item | Estimate | Assumption |
|---|---|---|
| Best-case saving | ≈ $0.003 | Every lookup hits and the returned entry costs no tokens. Impossible. |
| Describing the cache tool | ≈ $0.003 | ~150 prompt tokens × 2 sessions |
| Each lookup | ≈ $0.0006 | ~30 output tokens; a miss pays this on top of the original read |
| **Net** | **zero to negative** | |

The API cache already makes re-reading context cost 0.05× input. A local cache saves tokens only when it returns something smaller than the raw bytes (a digest of a large log or of test output).

**When it would start to pay.** When (raw − digest) exceeds about 400 tokens per link, plus 70 per lookup, shared by 3 or more consumers. Examples: N fixers fanning out over the same multi-thousand-token log, or reruns over a large unchanged codebase.

**If that happens, a sketch**
- Storage: per repo, under the auto home.
- Eviction: LRU plus pin.
- Size: `cache.max_mb` clamped to [1, 1024] at load, the same pattern as KAT's `max_bytes`. An entry larger than the cap is refused.
- Agent interface: `auto cache get <key> [--lines a:b]` and `auto cache put <key> --deps <files>`.
- Staleness: re-stamp the dependencies on every read and refuse stale entries.
- Ordering: limited to metadata (`pin`, `unpin`, `hot`, `cold`), with a per-link quota on pins and a JSONL audit log. The manifest is sorted by key, not recency, so it never breaks a prompt prefix.

**Primitive or recipe.** It is not a missing building block. KAT packets with freshness checks, handover snapshots and `auto resume` already make up a validated findings cache.

## 4. How to validate

1. Rerun the context benchmark with `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` and `CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL=5m` for every arm.
   - Predicted cost per run: single ≈ $0.089, subagent ≈ $0.203, auto ≈ $0.247, auto_kat ≈ $0.222.
   - Check: every write lands in `ephemeral_5m_input_tokens`, and no mid-session drop in cache reads appears (a sign of expiry).
2. A second rerun with quick wins 2–5 applied. Expect auto_kat to fall below subagent.
3. Add a cheaper-investigator arm.
4. Measure one link's starting context in a real repository that has CLAUDE.md and memory.

Note for the context README: the arms ran at different cache TTLs. Subscription `-p` sessions get 1 hour, subagents 5 minutes. That accounts for about $0.027–0.037 of the gap.
