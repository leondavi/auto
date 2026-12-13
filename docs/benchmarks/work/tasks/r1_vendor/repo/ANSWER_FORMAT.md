# answer.json

Write `answer.json` in the top folder:

```json
{
  "choice": "<the library that meets every requirement>",
  "matrix": {
    "<library>": {
      "R1": {"meets": true, "source": "sources/<file>.md", "quote": "<text copied exactly from that file>"},
      "R2": {"meets": false, "source": "...", "quote": "..."}
    }
  }
}
```

- `matrix` has all six libraries (`quill`, `ferry`, `tandem`, `osprey`, `lark`, `wren`), each with all ten requirements `R1`–`R10`.
- `meets` is `true` or `false` for the library's current release as of 2026-12-01.
- `quote` is the passage that settles it, copied exactly from `source` (one line or part of one).
- `python3 tools/check_answers.py` checks the format and that every quote is really in its source. It does not check whether the answers are right.
