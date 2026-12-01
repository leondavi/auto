---
name: action-item-checklist
description: Format and rules for action-item checklists in meeting notes
---

# Action-item checklist conventions

## Format

Each item is one GitHub-style task line:

```markdown
- [ ] **Owner** — Action sentence starting with a verb — due YYYY-MM-DD
```

Examples:

```markdown
## Action items

- [ ] **Priya** — Draft the vendor termination notice — due 2026-12-04 ("Friday")
- [ ] **Sam, Lee** — Send the Q1 roadmap deck to the leadership group — due 2026-12-10
- [ ] **TBD** — Check whether the staging certificate expires before launch — due TBD
- [x] **Alex** — Book the offsite venue — due 2026-11-30
```

## Rules

- **Owner:** shown in bold and listed first. For several owners, separate the names with commas. Use the names as written in the notes, consistently, with no @handles unless the notes use them. If nobody is named, write `**TBD**`.
- **Action:** imperative, specific and self-contained (say what, and for whom or where). Write it as one sentence with no trailing period, under about 15 words.
- **Due:** always ISO `YYYY-MM-DD`. Keep the original wording in parentheses when it was relative. If no date was given, write `due TBD`. If a date is uncertain, add `?`.
- **Order:** sort by due date, earliest first, with `TBD` dates last. Among items with the same date, keep the order they appear in the notes.
- **Checked state:** use `[x]` only when the notes say the item is already done. Never untick an existing `[x]`.
- **Section:** the checklist goes under exactly one `## Action items` heading at the end of the notes file.
- **Honesty:** never make up owners, dates or tasks. `TBD` is always better than a guess.
