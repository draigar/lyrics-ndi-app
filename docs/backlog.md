# Backlog

Deferred features, with the open questions that are blocking each one. Nothing here
is in the way of the core pipeline: paste/search lyrics -> sort into two-line cards
-> export or send over NDI.

## 1. vMix text-input export

Write the on-air card straight into a vMix title/text input over its control API
(`POST /api/vmix` style, XML command body) instead of relying on an operator
retyping it, so the lower third never depends on a human at the keyboard.

Shape we would send: a title preset plus a per-line value, one value per card,
updated on advance. That keeps vMix's own formatting and animation, and means the
NDI video feed is only one of two outputs.

Open questions:

- **The exact vMix API function name for the installed version.** The command
  vocabulary has moved before (`TitleInput` vs `Title`, and the per-overlay
  shortcut keys changed shape around vMix 24/25/26). We need to read the function
  list off the *installed* version — either the API help page on the running
  machine or a probe call — before writing the client, not from the online docs.
- Whether the preset should be addressed by name, by index, or by short name,
  because indexes shift when presets are added.
- Whether vMix passes alpha through from the NDI source on our version, or whether
  the `Chroma` background is required. (Same question the background default is
  waiting on during rehearsal.)

## 2. EasyWorship schedule export

Push the sorted cards, or the whole song, into an EasyWorship service so the words
sit in the schedule instead of beside it.

Open questions:

- **What's in its songs/database folder, and which version.** EasyWorship 6 and 7
  are not the same story: 6 leaned on files on disk, 7 moved to SQL Server
  LocalDB. We need to look at the actual folder on the machine in use —
  specifically whether song bodies are plain text, SQLite, or SQL Server — before
  choosing an approach.
- Whether we write into the database directly (risky, version-dependent, needs the
  connection string) or drop a `.sng`/text export into a watched import folder.
- Which version is actually installed, and whether the service is open at the time
  we export (SQL Server LocalDB will refuse to attach if it is).

## 3. Local library import of song exports

Read song files off disk into the same sorter, so a known catalogue can be browsed
and pushed without re-typing or re-fetching from the web.

- `.sng` (SongPrint/Generic) — chord+lyric interlinear format, tags per line.
  Needs its own parser; chords and lyrics are interleaved, not separated.
- `.pro` (ProPresenter) — XML. Straightforward to parse, but the tag names vary by
  ProPresenter version.
- Plain-text exports — one theme's worth of songs concatenated, with the song title
  and author lines in a header block. The sorter's `drop_header` should mostly
  cover this, but we need to know the delimiter between songs.

Open question: whether a single import is one song or a whole theme, and therefore
whether the library view needs a file browser or just a folder picker.

## 4. Non-English lyrics

Sorter, renderer and layout all assume Latin-script text for now.

- Line breaking: currently a word-boundary split on whitespace. Japanese, Chinese
  and Thai do not break on spaces, so the hard-wrap needs a script-aware breaker
  (or a dictionary-based one) or long lines will run off the frame.
- Shaping: RTL scripts (Hebrew, Arabic) need bidi reordering and letter shaping
  that neither `ab_glyph` nor `fontdue` does on its own. Those need a real text
  shaper, which is a much bigger step.
- Font: the default face may not have the glyphs at all. Fallback glyph lookup per
  codepoint is required before per-script faces are optional.
- Sorting of section labels: "Estribillo", "Kehrseite", "Refrain" need to join the
  label regex, or at least a configurable list.

Likely order: Latin diacritics and Greek/Cyrillic first (free, the font already
covers some), then CJK line breaking, then shaping last.