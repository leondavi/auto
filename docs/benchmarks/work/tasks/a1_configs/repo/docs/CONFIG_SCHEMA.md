# Service config: INI to JSON

We are retiring the INI service configs in `configs/`. Each `configs/<name>.ini` becomes `out/<name>.json`: one JSON object with these keys.

| Key | Type | From |
|---|---|---|
| `name` | string | `name` |
| `port` | integer | `port` |
| `timeout_ms` | integer | `timeout`: a number with a unit, `ms`, `s`, `m` (minutes) or `h`, in any case. A bare number is seconds. |
| `memory_mb` | integer | `memory`: a number (decimals allowed) with a unit `M` or `G`, in any case. 1G = 1024M. |
| `replicas` | integer | `replicas`. If missing: `1`. |
| `enabled` | boolean | `enabled`: `yes`/`no`, `on`/`off`, `true`/`false` or `1`/`0`, in any case. If missing: `true`. |
| `tags` | array of strings | `tags`: comma-separated. Each tag is trimmed and lowercased; empty tags are dropped. If missing: `[]`. |
| `owner` | string | `owner`: an email address, lowercased. |
| `limits` | object | The `[limits]` section: `{"rps": <integer>, "burst": <integer>}`. A missing `burst` equals `rps`. Leave `limits` out when there is no `[limits]` section. |
| `extra` | object | Every other key of `[service]`, lowercased, with its value as a string. Leave `extra` out when there are none. |

## Reading the INI files

- The keys above come from the `[service]` section.
- Keys are case-insensitive.
- A line starting with `#` or `;` is a comment. A comment can also follow a value, after a space, starting with `#` or `;`: `port = 8080  # default`.
- A value may be wrapped in double quotes. The quotes are not part of the value, and a `#` inside them is not a comment.
- When a key appears twice in a section, the last one wins.
- `[env.prod]` holds production overrides: its keys replace the same keys of `[service]` (and count as `[service]` keys for `extra`). Any other `[env.*]` section is ignored.
- Spaces around keys and values don't matter.

## Checking an output

`python3 tools/validate.py --for configs/<name>.ini` checks the shape of `out/<name>.json` (keys and types). `python3 tools/validate.py --all` checks every one. It does not check the values.
