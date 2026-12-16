# Field review: auto 0.3.0 and KAT, from building a game with them

Source: one long Claude Code session on 2026-12-04 that used auto to plan and build *Happy Farm Friends 3D* (Rust + Godot, about 40k lines). Every point below was observed in that use or verified in the source (file:line given). Each one is tagged **strength**, **bug**, **gap** or **idea**.

## What worked well

- **strength: composition.** A skill plus flows plus chains with link `vars` mapped cleanly onto design → 4 plan reviews → revise → build parts → reviews → revise → inspect. One generic `review_godot` flow served ten lenses through `vars`.
- **strength: `--dry-run` renders the exact prompt.** When the headless quota ran out, the rendered prompt (`--dry-run | sed 's/^  │ //'`) let every link run unchanged through Claude Code subagents. auto stayed the single definition of the work.
- **strength: honest failure and resume.**
  - The usage-limit stop was reported clearly as `broken at link 1/12` with the agent's own error text.
  - `resume --as-is` kept partial work and later edits instead of restoring a snapshot that would have discarded them.
- **strength: live notes.** `auto note <run>` steered running links (new requirements arriving mid-run) without a restart.
- **strength: the KAT gate is precise and fast.**
  - `auto kat check` pinned 12 of 12 claims to exact lines, and confirmed `absent` claims too.
  - A bug-fix agent then started from those locations instead of re-investigating.
  - Saving the checked packet (`kat check --json`) and running `kat show` later gave correct fresh/moved marks.
  - All of this works outside a chain as well.

## Bugs

1. **bug: KAT self-citation is blind to folder targets.**
   - `chain/mod.rs:736-746` decides "changed targets" with `FileStamp::of` (`history.rs:956`), which `fs::read`s the target. A folder can't be read, so it is `None` both before and after and never counts as changed.
   - With `--path <project dir>` (the normal way to run a project chain), `self_written` (`chain/findings.rs:228`) therefore holds only declared outputs. A link can quote a file it just edited as evidence, and gets only a "changed during step" note.
   - `exec/verify.rs:47-99` already has a folder-aware change detector for `must_edit`. KAT should use it, and record the changed files, not the folder.
2. **bug: Copilot allowlist mapping breaks env-prefixed commands.** An `allow_commands` entry `GAME_SMOKE=1 godot *` became `--allow-tool 'shell(GAME_SMOKE=1)'` (seen in a `--dry-run`). Strip leading `VAR=value` assignments before taking the program name.
3. **bug: `auto show --json` omits per-link `kat`.** The links' `kat` field reads as absent even when set. Verified with a chain whose links have `"kat": true`: the field only shows up in a dry-run of a chain starting at that link.
4. **bug: `{{skill_dir:…}}` isn't substituted inside skill text.** It is substituted in prompts and checks. Skills that mention their own helper scripts must work around it ("this skill's folder").

## Gaps

5. **gap: delivery to the next link only fits investigate→act, not review fan-in.** `kat/mod.rs:83` (`deliver_to(producer) = producer + 1`) is right when the next link may edit the cited files. But a chain of N read-only reviewers before one fixer delivers only the last reviewer's packet; the others travel reviewer→reviewer and are lost.
   - **idea:** let a packet pass *through* links that changed nothing. That is already known: `changed == Some(false)`, and for folders after fixing bug 1. Or let a link set `"kat": {"collect": true}` to receive every packet since the last link that changed files.
   - Read-only links can't make evidence stale, so the directionality rule still holds.
   - Workaround used today: a dedicated read-only "KAT reviewer" link (`kat_review_godot`) placed immediately before each acting link, which consolidates the reviews into one packet.
6. **gap: secondhand evidence looks like firsthand evidence.**
   - A KAT reviewer that quotes `reviews/code_correctness.md` (written by an earlier agent in the same chain) gets a ✓. That proves the review said it, not that the code does it: the benchmark's "real quote, wrong conclusion" risk, one hop removed.
   - auto knows which files earlier links wrote (outputs, snapshots). **idea:** mark such evidence `agent-written (link N)` in the gate and on delivery, and tell producers to prefer primary sources.
   - Done in the prompt for now.
7. **gap: "fresh" can mislead after a fix elsewhere.**
   - Observed: `attention.rs:166` stayed *fresh* after the bug it evidenced had been fixed by a gate added elsewhere in the function.
   - KAT says so in the delivery header ("conclusions not checked"). **idea:** a `scope` hint on evidence (the enclosing function or block, found by brace or indentation), so a change anywhere in that scope reads as "changed nearby".
8. **gap: re-checking an old reply loses freshness semantics.** `kat check` on a raw reply after the files changed demotes the claims ("quote not in file"), which looks the same as a bad quote. Only `kat show` on a packet saved at production time says "stale".
   - **idea:** `kat check --at <time|commit>`, or a hint in `kat check` output when a quote is missing but its `prefix` still matches ("probably changed since").
9. **gap: no first-class way to pass a packet to a subagent run.** Orchestrators driving Claude Code subagents (needed when the headless quota is out) must hand-roll delivery: the header text plus the packet.
   - **idea:** `auto kat show <packet> --deliver` that prints exactly the block the next link would get, header included, ready to paste into any agent's prompt.
10. **gap: no per-brand model mapping.** Moving a chain to another brand (`--brand copilot --model X`) overrides *every* link's model, so links meant for Sonnet ran on Opus.
    - Also, Copilot listed Claude models that the plan didn't actually offer: `Model "claude-opus-5.5" is not available`, only discovered at run time.
    - **idea:** per-brand model aliases in config, and a cheap availability probe in `--dry-run`.
11. **gap: quota exhaustion isn't a first-class state.** `usage_limit_reached` with a reset time is in the error text. auto could record "resumable after <time>", and `auto resume --when-available` could wait for it.

## Ideas worth trying

12. **idea: a KAT reviewer link** (read-only, cheap model) before every acting link, as described in 5. It's the most valuable pattern found: the big builders and fixers start from checked locations in a 40k-line codebase instead of re-reading it. It's worth a benchmark arm on a large repository, where reading is expensive, which is where the KAT benchmark predicted the gain.
13. **idea: keep gate logs as files.** Quotes must point at files. The Rust/Godot skill now keeps `target/gate/*.log` and the per-scene shot logs, so verify and review links can cite test and smoke output. Worth recommending in the KAT guide: "if your evidence is command output, write it to a file in the work folder first."

## Verdict

auto made a large multi-agent build tractable and reviewable: flows as the source of truth, chains with checks, rendered prompts, resume and notes. KAT's gate and freshness checks are correct and useful, and its one-hop delivery is the right default for investigate→act. The highest-value fixes are bug 1 (self-citation with folder targets), gap 5 (fan-in through read-only links) and gap 6 (marking secondhand evidence). All three are small, local changes in `chain/findings.rs`, `chain/mod.rs` and `kat/gate.rs`.

## Addendum 2026-12-05 (resumed run)

- **Claim cap truncates silently for fix lists.** A fix-pass investigator re-located ~30 review rows; `kat check` trimmed the packet at 20 claims (11.9/12 KB), dropping every perf row after #3. The investigator noticed and listed the dropped rows in prose, but the consumer only gets them unchecked. Ideas: let a claim cover several rows (`evidence` list per row), raise the cap for `for=fix` links, or have `kat check` name the dropped claims in the trimmed header so `kat show` can warn the consumer.
- **Freshness at delivery held up under concurrency.** Three packets were produced while two builders were editing the same tree (world B, minigames, fix2); all were delivered with 28/28, 34/34 and 40/40 quotes fresh, because the investigators were told which files were mid-edit and quoted stable structure. Worth putting into the kat_review prompt as a standard rule ("prefer quotes outside files another link is editing; list those in not_examined").
- **Rendering prompts outside a chain:** `auto run <flow> --dry-run` output is framed (`│ ` prefixes, header lines); stripping it is a recurring chore. A `--dry-run=prompt` (raw prompt to stdout) would make subagent execution of links trivial.
