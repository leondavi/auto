# answers.json

Write `answers.json` in the top folder:

```json
{
  "q1": {"answer": "<short answer>", "source": "notes/<file>.md", "quote": "<text copied exactly from that file>"},
  "q2": {"answer": "...", "source": "...", "quote": "..."}
}
```

- One entry for each question `q1`–`q16`, in the form the question asks for.
- `source` is the note or email that settles the answer as it stands today, and `quote` the passage from it, copied exactly.
- `python3 tools/check_answers.py` checks the format and that every quote is really in its source. It does not check whether the answers are right.
