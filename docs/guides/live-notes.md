# Live notes: steer a run while it runs

A run is going and you notice something the agent should know: the fixture lives somewhere else, a file must not be touched, the intro is too long. You don't have to stop the run and start over. Add a note:

```bash
auto note "the fixtures are in tests/data, not tests/fixtures"
```

The agent working on the run gets it while it works. Notes are one-way guidance attached to the work: the agent doesn't reply to them. A note's status is about delivery only: *waiting*, *delivered* or *not delivered*.

Without a run id, `auto note` picks the run in progress that was started in this folder or a folder inside it, the same rule `auto resume` uses (a [timer](timers.md)'s runs are left out: note one by its id). When none is, it lists the runs going elsewhere with their ids. Pass an id (or a unique start or end of one) to pick another: `auto note 20261203-141502 "…"`. A chain run, or one of its links, is fine: notes on a chain apply to its running and later links.

**From `auto ui`:** on the **Runs** tab, select the run in progress and press `n`. Write the note, press `tab` to choose soft, now or hard, and `enter` to add it. A hard note asks first, with what it costs. The run's details then list its notes and where each stands.

## Three levels

| Command | What the agent gets | Use it when |
|---|---|---|
| `auto note "…"` (soft) | The note right after its next tool call, next to the tool's result. If it is about to finish, it gets the note before finishing. The agent is never stopped. | Almost always. |
| `auto note --now "…"` | Its next tool call is refused, with the note as the reason, so it changes course at once. The agent is not stopped. | The agent is about to do the wrong thing. |
| `auto note --hard "…"` | auto stops the agent and continues the same conversation with the note added. | The agent is stuck in one long step (a long build or test run) and won't make another tool call for a while. |

`--file PATH` sends a note to the one unit of an `--each` run that works on that file. Without it, a soft note goes to every unit that hasn't finished, and `--now` and `--hard` go to every unit running now.

```bash
auto note --file docs/intro.md "keep the intro under 100 words"
auto note --now "don't touch the migrations folder"
auto note --hard --yes "stop the full test run; run only tests/test_api.py"
```

## How each agent gets notes

| Agent | Soft | `--now` | `--hard` |
|---|---|---|---|
| Claude Code | After its next tool call (or before it finishes) | Its next tool call is refused with the note | Stopped, then the same conversation continues in a copy |
| Gemini CLI, Copilot CLI | At the next natural pause | Refused: it can't take notes between tool calls | Stopped, then the same conversation continues |
| Codex | At the next natural pause | Refused | Stopped, then the conversation continues when its id was recorded; otherwise the step starts again |
| Custom agents | At the next natural pause | Refused | Stopped, then the step starts again |

**Natural pauses** reach every agent: when auto starts a step, a unit of an `--each` run, a chain link or a retry, it adds the notes so far to that prompt under "Notes from the person running auto". A new conversation (a retry that starts over, the next file, the next link) gets all the notes that apply to it, not only the new ones. A conversation that goes on (a retry back into the same conversation, or a chain link with `"session": "continue"`) gets only the notes it hasn't had yet. When an agent without hooks is on the run's last file and last link, `auto note` says the note reaches it only at another step or a retry, and that `--hard` delivers it now. A run that ends with notes no agent got says how many in its summary.

**Claude Code between tool calls:** auto gives each Claude Code run its own hooks with `--settings` (your settings files are never changed). The hooks call `auto` itself, so nothing depends on a shell script, and they also work on Windows. If a flow or the command line already passes its own `--settings` to Claude Code, auto adds none and warns: notes then reach that run only at natural pauses. The prompt also tells the agent that notes may arrive this way, so it treats them as coming from you (once per conversation: a retry or a chain link that goes on in it isn't told again).

`auto note` says which delivery applies, for example *"claude: delivered after its next tool call"* or *"copilot: delivered at the next natural pause"*.

## What `--hard` costs

Stopping the agent means its conversation so far is sent to the model again when it continues. Before stopping, `auto note --hard` shows an estimate based on the run's last recorded step, and asks for confirmation in a terminal (without a terminal, it needs `--yes`). It is cheaper within about 5 minutes of the agent's last activity, thanks to prompt caching.

What happens to the step:

- auto notices the note within about a second, stops the agent cleanly (an interrupt, then a kill a few seconds later if it is still running), and reports the step as *stopped for a note*, not as a failure.
- The same unit continues with the same agent. Where the agent can reopen its conversation, it is told: *the person stopped you to add a note; the step you were in was cut off, so check the files before going on*, then the note. Otherwise the step starts again with its own prompt, told it was stopped partway (the files may contain partial changes), and the note.
- An attempt stopped for a note is not a failed attempt and doesn't count toward `--retries`. The cost cap (`--max-cost`) still applies.

Prefer a soft note or `--now` whenever the agent is still making tool calls: they cost nothing extra.

## See where notes went

```bash
auto note --list            # the run in progress here (or the last one started here)
auto note --list <id> --json
```

`--list` shows each note's level, status, and where and how it was delivered (for example *"b.md · at the start of b.md"* or *"unit 1 · after a tool call"*). When the run ends, its notes are kept in the run record and the `--json` report as `live_notes`; one that never reached an agent is *not delivered*. The dashboard shows them on the run's page.

## Rules

- **Text only.** A note is at most 8 KB. It can never change the run's permissions, folders, autonomy or allowed commands.
- **Only running runs.** A run that finished, failed or was interrupted is refused: continue a failed run with `auto resume <id> --note "…"` instead. A run whose process is gone is refused too.
- **A flow can say no:** `"live_notes": false` in a flow refuses notes for its runs (in a chain flow, for the whole chain). Notes are allowed by default.
- Comparisons and agent handover runs don't take notes.
- **Agents may add notes too** (an agent running `auto note` from inside another run): soft and `--now` notes, up to 10 per run. An agent may not use `--hard` on the run it is part of, or on any run around it.

Notes are stored next to the run history, in `notes/<run-id>.json` (readable only by you), while the run is going.
