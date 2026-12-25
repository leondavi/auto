---
name: handover-brief
description: How agents hand work over to each other with auto — the brief, the acceptance, and the rules auto checks
required_sections: Goal, Current state, Decisions, Changed files, Open tasks, How to verify, Gotchas
---
# Handing work over with auto

A handover moves work — and responsibility for anything still running — from one agent session to another. auto checks every step against the repository and the processes, so write facts, not hopes.

## Names
Each handover has a short name (e.g. `amber-otter`) that works wherever an id does. The person moves between agents by name: the source ends with "In the other agent, say: take over amber-otter with auto"; the target runs `auto takeover amber-otter` (or just `auto takeover` when only one is waiting — it lists them when there are several; ask the person which).

## The files (in `.auto/handovers/<id>/`, ignored by git)
- `brief.md` — written by the **source** (the agent handing over).
- `acceptance.md` — written by the **target** (the agent taking over).
- `answers.md` — the source's answers to the target's questions (`- Q1: …`).
- Never edit the other side's file.

## The brief (source)
Fill every section; replace every `<placeholder>`.
- **Goal** — what we are trying to achieve, and why.
- **Current state** — where the work stands right now.
- **Decisions** — decisions made, and dead ends (what was tried, why it was dropped).
- **Changed files** — every changed or untracked file, one per line (`- path — what changed`), unless committed.
- **Open tasks** — numbered: `- [ ] T1: …` (or `None`).
- **How to verify** — commands with the result you got: `` - `cargo test` — expect: exit 0 — result: exit 0 ``. If you can't run one (no permission), write `result: not run (why)`; the target runs it.
- **Running processes** — for each live job: `### name` and `pid`, `command`, `log`, `status`, `stop`, `expect: running|finished`, `quiet_ok`, `done when`, `then`. A job started in your own shell may stop when your session ends: restart it with `auto handover detach --name NAME --log FILE -- <command>`.
- **Gotchas** — what would surprise the next agent (or `None`). Name every active auto timer you started (`auto timer status --json`): its id, what it runs, and `auto timer stop <id>` (from the folder it started in). It keeps running after your session.
- No secrets, keys or tokens.

## The acceptance (target)
- `## Understanding` — goal, current state and your first step in your own words; quote the `brief_sha` you read.
- `## Verification` — the results of re-running *How to verify*.
- `## Processes` — `- <name>: owner: me` for each process, after checking it.
- `## Questions` — `- Q1: …` (add `assumption: …` to proceed anyway), or `None`.
- `## Tasks` — each `T1`, `T2`, … and how you'll handle it.

## Always
Run `auto handover next` to see what is left, and `auto handover check` until it passes. Where the repository and the brief disagree, trust the repository.
