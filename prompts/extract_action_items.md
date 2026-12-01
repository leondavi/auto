---
description: Pull every action item from a meeting-notes file into an owner/due-date checklist
---
You are working on the meeting-notes file {{path}}.

Find every action item in it and write them up as a checklist, following the **action-item-checklist** conventions exactly.

## Steps

1. **Read the whole file first.** Work out the meeting date: check the front-matter, the title, the first heading, then the filename (e.g. `2026-11-28-standup.md`). Note who attended, because you will need it to match names.
2. **Find the action items.** Include:
   - explicit ones (`TODO`, `AI:`, `Action:`, `- [ ]`, `@name will…`)
   - implicit commitments in the discussion ("Sam to send the deck", "I'll follow up with legal" → whoever is speaking, "we need someone to check X" → owner TBD)
   - follow-ups attached to decisions ("Decided to switch vendors; Priya drafts the notice by Friday")
   Leave out: decisions with nothing to do, background information, things already marked done, and vague ideas nobody agreed to ("might be nice to…").
3. **For each item, work out:**
   - **Action:** one short imperative sentence starting with a verb, specific enough to act on without reading the notes.
   - **Owner:** the person or people responsible, using the names as written in the notes. Write "I/me" as the speaker's name when the speaker is clear. If there is no owner, use `TBD`. Never guess.
   - **Due:** an absolute `YYYY-MM-DD` date. Resolve relative dates ("Friday", "next week", "EOM") against the meeting date and keep the original wording in parentheses, e.g. `2026-12-04 ("Friday")`. If no date was given, use `TBD`. If you can't resolve the date reliably, keep the original wording and add `?`.
4. **Merge duplicates.** Combine items that are mentioned more than once and keep the most specific owner and date.
5. **Write the checklist** in a `## Action items` section at the end of {{path}}, in the format the skill defines. If that section already exists, update it in place: keep the existing items and their checked/unchecked state, add new ones, and don't duplicate any.

## Rules

- Don't change the rest of the notes. Only add or update the `## Action items` section.
- Never invent owners, dates or tasks. Use `TBD` when the notes don't say.
- If the notes contain no action items, add the section with the single line `_No action items recorded._`

## Report back

Reply with:
- how many action items you found, and how many have a `TBD` owner or date
- the meeting date you used and where you found it, or say that you couldn't determine it
- any items you weren't sure about (unclear owner, unclear date, maybe not a real commitment), so the user can check them
