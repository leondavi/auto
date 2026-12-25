# Creating flows

A flow is a saved job for an agent: *which instructions to send, which conventions to follow, and which files to work on*. Writing good instructions is work — so let an agent do it. You describe, you approve.

## With the UI (easiest)

1. `auto ui`, then the **Create** tab.
2. Type what the flow should do, e.g. *"review a pull request's changed files and list risky changes"*. Press `enter`.
3. Your agent drafts the flow **read-only** — nothing is written yet.
4. Review every file it proposes, shown in full on the right.
5. Choose where to keep it under **Save to** (see below).
6. Press `a` to approve and save, `r` to ask for changes ("also check for missing tests"), or `n` to discard it (auto asks first; your description stays, to draft again).

`ctrl+b` switches which agent drafts the flow.

### Where it is saved

A flow names its prompts and skills, so the three are saved together. Under **Save to**, pick a place with `←` `→` (or `↑` `↓`, or a click); the files on the right change to match before anything is written:

- **This auto home**: the default; found whenever auto uses this home.
- **Your personal flows** (`~/.auto`): available from every folder.
- **This project**: the folder you started `auto ui` in, when it is outside the auto home. It also gets an empty `auto.config.json`, so auto finds the flow when it runs there.
- **Also searched**: this home's other flows folders, if it has any.
- **Browse…** (`b`): any folder; `ctrl+r` uses the folder shown.

Your choice is kept until you quit. If you save somewhere auto doesn't look from this home, it asks whether to add that folder to auto's folders. Only a yes changes `auto.config.json`, and only those folders are saved (other settings you changed but didn't save stay unsaved). The Saved screen shows where the flow went and the command that runs it.

Chains built on the Flows tab (`c`) are always saved in this home, where their links are found.

## From the command line

```bash
auto create "turn meeting notes into a checklist of action items with owners and due dates"
```

You see the same proposal and answer `y` (save), `r` (revise — say what to change) or `n`. Add `--name my_flow` to pick the name, `--brand gemini` to pick the agent, `--to ~/team-flows` to save into another folder, or `--yes` to save without asking (useful in scripts).

auto checks every proposal before saving: names are valid, nothing is overwritten, and every prompt or skill the flow names really exists.

## Inside your agent's own session

Teach your agents how auto flows work, once:

```bash
auto teach --user
```

This installs an `auto-flows` skill into Claude Code, Copilot, Gemini and Codex (in `auto ui`: `t` on the Brands tab). Afterwards, in your usual agent session, just ask:

> make an auto flow that writes release notes from the commits since the last tag

The agent knows the format, where your folders are, and how to check its work (`auto show`, `--dry-run`).

## By hand

```bash
auto new release_notes
```

creates `flows/release_notes.json` and `prompts/release_notes.md` for you to fill in (`--to DIR` puts them in `DIR/flows` and `DIR/prompts`, and tells you how auto will find them). The full format is in the [flow format reference](../technical/flow-format.md).

## What makes a good flow

- **One job per flow.** "Proofread" and "translate" are two flows.
- **Least privilege: give it only the tools it needs.** `"tools": ["read"]` for a review, `["read", "edit"]` for a flow that edits, and `"shell"` only with `allow_commands`. What the agent doesn't load it can't misuse, and it costs no context: with Claude Code, every turn starts about 13k tokens lighter. `auto show <flow>` says *tools: all* when a flow doesn't set it. See [`tools`](../technical/flow-format.md).
- **Conventions go in skills, tasks go in prompts.** A skill like `friendly-docs` can serve many flows.
- **Say how to report back.** A prompt that ends with "reply with a three-bullet summary" gives you useful output in logs and CI.
- **Use `sequential` mode for multi-pass work** — draft, then review, then polish — each pass sees the result of the previous one.
