# Adding an agent

Most agent CLIs need **no code at all**: describe the command line as a custom brand in `auto.config.json`:

```json
{
  "custom_brands": [
    { "id": "aider", "binary": "aider", "args": ["--yes-always", "--model", "{model}", "--message", "{full_prompt}"] }
  ]
}
```

Placeholders: `{prompt}`, `{system}`, `{full_prompt}`, `{model}` (an argument with `{model}` is dropped, together with the flag before it, when no model is set), `{effort}` (the flow's `effort`, dropped the same way when unset), `{targets}` (the target files: one argument each when `{targets}` is a whole argument, space-separated inside a longer one) and `{path}` (the first target). With no prompt placeholder, the full prompt is sent on stdin.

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
   - `req.tools` (a flow's `tools`: `read`, `edit`, `shell`, `web`, `agents`, `skills`, `mcp`; `None` means everything) → the CLI's setting for which tools the model sees at all, if it has one. Return `true` from `narrows_tools` only when the CLI really hides the rest; otherwise auto warns that the agent loads its full tool set. What it can't take away goes in `tools_gap` (a warning),
   - `req.effort` (`low` … `max`) → the CLI's reasoning-effort flag, if it has one; return `true` from `supports_effort`, otherwise auto warns. Skip it when `req.extra_args` already sets that flag (`has_flag`),
   - `req.usage_file` → for a CLI that writes its usage to a file rather than in its JSON output; read it back in `usage_from_file`.
2. **`native_layout()` / `render_command()`** — where the CLI keeps commands and skills, and how a flow looks as one of its commands. Use `CommandDoc::body_with(path_syntax, files_syntax)` to map placeholders.
3. **Conversations (optional)** — so runs print a resume line and the agent can take part in [handovers](../guides/agent-handover.md): add the CLI to `brands/session.rs` — `caps()` (can auto choose a new conversation's id? resume headless? fork into a copy?), `args()` (the flags for `Session::Assign` / `Resume` / `Last`), `resume_line()` (what a person types to get back in) and `interactive()` (open it with a first message) — and call `session::apply(id, req, &mut args)` in `build`. If the CLI reports its conversation id in JSON output, `usage::parse` picks up `session_id` / `sessionId` / `thread_id`.
4. Register the type in `brands::registry` (`brands/mod.rs`).
5. Add unit tests next to the adapter (see the existing ones) and run `cargo test`.

The scanner, settings UI, fallback, compare, reports and export pick the new agent up automatically.
