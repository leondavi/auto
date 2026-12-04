# Release notes style

Release notes are for users, written from the changelog fragments in `fragments/`.

1. The first line is `# Release 4.2.0`.
2. Then up to three sections, in this order and with exactly these headings:
   `## Added`, `## Changed`, `## Fixed`. Leave out a section with no items.
3. One bullet (`- `) per user-facing fragment, in the section matching its
   `type:`. Fragments with `type: internal` are never mentioned.
4. Each bullet is one sentence of at most 16 words, starts with a capital
   letter and ends with a full stop. Say what the user gets, not how it was built.
5. No pull request numbers, no @handles, no file names, no backticks.
6. The last line is `Thanks to N contributors.`, where N is the number of
   different people (`by:`) behind the fragments that are mentioned.
7. Nothing else: no introduction, no blank bullet, no "TODO".
