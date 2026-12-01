# Adding an agent

Most agent CLIs need **no code at all**: describe the command line as a custom brand in `auto.config.json`:

```json
{
  "custom_brands": [
    { "id": "aider", "binary": "aider", "args": ["--yes-always", "--model", "{model}", "--message", "{full_prompt}"] }
  ]
}
```

Placeholders: `{prompt}`, `{system}`, `{full_prompt}`, `{model}` (an argument with `{model}` is dropped, together with the flag before it, when no model is set), `{targets}` (the target files: one argument each when `{targets}` is a whole argument, space-separated inside a longer one) and `{path}` (the first target). With no prompt placeholder, the full prompt is sent on stdin.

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
   - `req.structured` → the CLI's JSON output flag (and return `true` from `supports_structured`).
2. **`native_layout()` / `render_command()`** — where the CLI keeps commands and skills, and how a flow looks as one of its commands. Use `CommandDoc::body_with(path_syntax, files_syntax)` to map placeholders.
3. Register the type in `brands::registry` (`brands/mod.rs`).
4. Add unit tests next to the adapter (see the existing ones) and run `cargo test`.

The scanner, settings UI, fallback, compare, reports and export pick the new agent up automatically.
