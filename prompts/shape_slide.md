---
description: Restructure a slide, or every slide of a deck, to follow the slide conventions
---
Reshape {{path}} so it follows the loaded slide conventions.

First work out what the file holds:

- **One slide.** Work on that slide.
- **A deck.** For example: Markdown slides separated by `---`, HTML `<section>` elements, a reveal.js / Marp / Slidev file, or an interactive deck with its own scripts. Work through **every** slide, keep the slides in their current order, and keep the story they tell together.

For each slide:

1. Identify the slide's single key message. In a deck, find it in the context of the slides around it.
2. Rewrite the title as that message: a full sentence, not a topic label.
3. Cut or merge body content until it fits the limits in the conventions. Move detail that doesn't fit into speaker notes, where the format has them.
4. Keep every fact and number. Change structure and wording, never meaning.

For a deck, also:

- Keep its machinery intact: slide separators, front-matter, layout and class attributes, embedded code, scripts, animations and interactive elements. Only change the text the audience reads.
- Don't add or remove slides unless a slide clearly carries two messages and the conventions require splitting it. Say so if you do.

Edit the file in place. Then summarise what you changed: three bullets for a single slide, or one line per slide for a deck.
