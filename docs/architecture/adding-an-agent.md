# Adding an agent

Most agent CLIs need **no code at all**: describe the command line as a custom brand in `auto.config.json`:

```json
{
  "custom_brands": [
    { "id": "aider", "binary": "aider", "args": ["--yes-always", "--model", "{model}", "--message", "{full_prompt}"] }
  ]
}
```

Placeholders: `{prompt}`, `{system}`, `{full_prompt}`, `{model}` (when no model is set, an argument with `{model}` is dropped; a bare `{model}` takes the flag before it along, so `--model {model}` and `--model={model}` both vanish and nothing else does), `{targets}` (the target files: one argument each when `{targets}` is a whole argument, space-separated inside a longer one) and `{path}` (the first target). With no prompt placeholder, the full prompt is sent on stdin: the safer choice, since a prompt on the command line can be longer than the operating system takes (Linux: 128 KiB in one argument; Windows: about 32,000 characters, 8,191 through a `.cmd` file), and auto then stops before the run and says so. An `id` may use letters, digits, `-`, `_` and `.`, and must be unique ignoring case; a custom brand whose id matches a built-in one (in any case, `Claude` too) replaces it. auto refuses a config that breaks these rules, or has a custom brand with no `binary`.

## A built-in adapter

For first-class support (permission modes, JSON usage, native export), add a folder:

```
src_rust/brands/<agent>/
├── mod.rs      // impl Brand: id, display name, binary, build(), supports_structured()
└── export.rs   // NativeLayout + render() for the CLI's own command format (optional)
```

1. **`build(&AgentRequest) -> Spec`** — map the request to arguments and stdin:
   - `req.prompt` / `req.full_prompt()` → stdin (keep prompts off the command line),
   - `req.model`, `req.add_dirs`, `req.extra_args`,
   - `req.autonomy` (`plan` / `edits` / `full`) → the CLI's permission flags,
   - `req.structured` → the CLI's JSON output flag (and return `true` from `supports_structured`),
   - `req.tools` (a flow's `tools`: `read`, `edit`, `shell`, `web`, `agents`, `skills`, `mcp`; `None` means everything) → the CLI's setting for which tools the model sees at all, if it has one. Return `true` from `narrows_tools` only when the CLI really hides the rest; otherwise auto warns that the agent loads its full tool set.
   - `req.allow_commands` → the CLI's allowed-command rules. Return `true` from `reads_allow_commands` when the CLI uses them and refuses other commands under `edits` (the prompt then lists them), and say in `command_rule_gap(pattern, autonomy)` when a rule allows more than the pattern, or can't be written at all (the default: no such setting under `edits`). Watch for such flags being deprecated: Gemini CLI 0.44.1 marks its `--allowed-tools` (which auto uses) deprecated in favour of its policy engine (`--policy`); it still works today.
   - `req.read_only_dirs` → keep them read-only if the CLI can; say in `read_only_gap` when it can't.
2. **What it can't do.** auto warns from these answers in one place (`compose::capability_gaps`), before a run, in `--dry-run` and in `auto show`, so claim only what the CLI really does: `reports_cost` (it reports a price in US dollars, not just tokens; else `--max-cost` can't count its steps), `caps_cost_in_step` (it can stop itself at `req.max_budget_usd`) and `honors_autonomy` (`req.autonomy` reaches the CLI; `false` for custom agents).
3. **`native_layout()` / `render_command()`** — where the CLI keeps commands and skills, and how a flow looks as one of its commands. Use `CommandDoc::body_with(path_syntax, files_syntax)` to map placeholders.
4. **Conversations (optional)** — so runs print a resume line and the agent can take part in [handovers](../guides/agent-handover.md): add the CLI to `brands/session.rs` — `caps()` (can auto choose a new conversation's id? resume headless? fork into a copy?), `args()` (the flags for `Session::Assign` / `Resume` / `Last`), `resume_line()` (what a person types to get back in) and `interactive()` (open it with a first message) — and call `session::apply(id, req, &mut args)` in `build`. If the CLI reports its conversation id in JSON output, `usage::parse` picks up `session_id` / `sessionId` / `thread_id`.
5. Register the type in `brands::registry` (`brands/mod.rs`).
6. Add unit tests next to the adapter (see the existing ones) and run `cargo test`.

The scanner, settings UI, fallback, compare, reports and export pick the new agent up automatically.
