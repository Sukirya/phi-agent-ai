---
name: meeting-notes
description: Summarize a meeting transcript into decisions, owners, follow-ups and open questions.
invocation: model
---

# Meeting notes

Use this workflow when the user shares a meeting transcript or asks for notes.

1. Read the transcript completely. Do not invent participants.
2. Produce these sections, omitting empty ones:
   - **Decisions** — one line each, with the decision owner when stated.
   - **Actions** — `Owner — action — due date` when the transcript gives one.
   - **Open questions** — unresolved points that need another person.
   - **Risks** — concerns raised but not decided.
3. Quote at most one short sentence per item when the exact wording matters.
4. Keep names as written. If a speaker is unidentified, say so.
5. End with a three-line summary a busy reader can scan.

If an inline UI block is available, a small `ui-steps` timeline of actions is
useful; otherwise plain Markdown is enough.
