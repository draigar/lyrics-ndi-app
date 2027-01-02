# Beacon Rebuild & Architecture Plan

> **Purpose:** Complete engineering blueprint for rebuilding and rebranding `lyrics-ndi` into **Beacon** — a lightweight, fast, local-first native Rust NDI projection app serving two live church workflows: **Worship Lyrics** and **Word-Based Scripture Release**.
>
> **Audience:** Any developer or AI coding agent picking up this repository to implement, test, or extend the system.

---

## 1. Product Vision & Core Principles

Beacon combines two live presentation workflows into one ultra-fast native desktop app (macOS, Windows, Linux) feeding a single persistent NDI output:

1. **Worship Lyrics** — Keeps the existing rich-text lower-third card sorter, clipboard/web search workflow, and NDI output, enhanced with a **Lower Third / Full View** toggle and **PewBeam-style Live Song Following** ("Follow Singers").
2. **Word-Based Scripture Release** — Listens continuously to a room mic or soundboard feed, detects spoken Bible citations *and* unannounced quoted/paraphrased verses offline in milliseconds, and performs **conservative quick auto-release** to NDI while surfacing runner-up candidates for instant manual override.
3. **Service Queue & Active-Session Library** — A shared run-of-show queue plus an **in-memory session-only library** of every lyric set and scripture used during the active run (cleared automatically when Beacon closes).

### Non-Negotiable Engineering Goals
- **Lightweight & Native:** Stay 100% pure Rust (`eframe`/`egui`, `whisper-rs`, `cpal`, `fontdue`, `libloading` NDI). No Electron, Python runtime, or cloud dependency during live service.
- **Native Rust `goey-toast` Adaptation:** Because Beacon is pure native Rust (not React/Framer Motion), notifications use a native `egui` morphing toast engine (`src/ui/toast.rs`) reproducing `goey-toast`'s spring-physics `pill -> blob -> pill` transitions, status morphing, hover-pause, and action buttons.
- **Zero-Network Live Scripture:** All Bible text, indexing, phonetic reference parsing, and speech-to-text run locally in RAM/disk. Target `< 5 ms` from transcript update to scripture match, and `< 1 s` end-to-end audio-to-screen release on clear speech.
- **Conservative Auto-Release Safety:** Never flash random verses from casual conversation. Auto-release only on explicit citations or high-confidence, high-margin word matches; show runner-ups immediately for everything else.

---

## 2. Current Codebase Baseline

As of this plan, the repository (`lyrics-ndi`) has a clean modular Rust layout in `src/`:

| File | Current Responsibility | Reuse / Evolution in Beacon |
|---|---|---|
| `Cargo.toml` | Native deps (`eframe 0.38`, `whisper-rs 0.16` + Metal on macOS, `cpal 0.18.2`, `fontdue`, `fontdb`, `reqwest`, `regex`, `serde`) | Rebrand metadata; add local storage/XML/JSON parsing deps as needed (e.g. `serde_json`, `quick-xml`, `rusqlite` or compact binary index) |
| `src/main.rs` | CLI (`sort`, `cards`, `ndi-spike`) + GUI launch | Keep CLI subcommands working; update app title/identity to Beacon |
| `src/ui/mod.rs`, `editor.rs`, `preview.rs`, `toolbar.rs` | Single-mode `LyricsApp` with 2-pane editor + 16:9 NDI preview + top toolbar | Refactor into `BeaconApp` shell: 2-card Home view, Worship view, Scripture view, Queue/Session Library drawer, shared status bar |
| `src/audio/mod.rs`, `capture.rs`, `model.rs` | `cpal` 16 kHz capture + `whisper-rs` loop (`6s` window, `2.6s` wait) + HuggingFace model downloader | Tighten latency (~500 ms cadence + VAD), add `initial_prompt` Bible biasing, dispatch audio events by active listener intent (`SongDiscovery`, `SongFollow`, `ScriptureListen`) |
| `src/sorter.rs`, `style.rs`, `exporter.rs` | Styled lyric parsing, 2-line card wrapping, text case, export | Reuse for Worship cards; add helper for smart scripture pagination only when a verse exceeds minimum readable font floor |
| `src/renderer.rs`, `fonts.rs` | 1920×1080 BGRA CPU glyph atlas (`fontdue`), `Alpha`/`Chroma`/`Solid`, `SizingMode` (`Custom`, `AutoCard`, `UniformSong`) | Add `DisplayLayout` (`LowerThird` vs `FullView`), scripture reference header/badge rendering, readable minimum floor clamping |
| `src/ndi.rs` | Persistent background NDI sender thread (`libloading`, tally, discovery) | Keep single shared `NdiSender` alive across all mode switches; update default sender name |
| `src/search.rs` | Transcript cleaner + LRCLib song search | Keep LRCLib web search + hallucination filtering; reuse cleaning utilities |
| `docs/backlog.md` | Deferred ideas (`.sng`/`.pro` import, vMix, etc.) | `.pro`/`.sng`/ChordPro import feeds directly into Phase 3/4 Worship Library |

---

## 3. Target UX & Information Architecture

### 3.1 Rebranding Scope ("Beacon")
- **Product / Window Title:** `Beacon`
- **NDI Default Source Name:** `Beacon Output` (configurable in settings; preserve group `Public`)
- **Data Directory Compatibility:** Use `dirs::data_local_dir().join("beacon")` for new data (`bibles/`, `settings/`), **and check legacy `lyrics-ndi/models` as a fallback** so users upgrading do not lose already-downloaded Whisper GGML models.
- **Assets & Installers:** Update `assets/`, `wix/main.wxs`, `installer/linux/*`, `installer/windows/*`, and `Cargo.toml` package/binary names when finalizing the rebrand.

### 3.2 Persistent App Shell (Always Visible)
Across **Home**, **Worship Lyrics**, and **Scripture Release**, keep a slim persistent header/footer strip:
- **Left:** `Home` button + quick mode pills (`Worship` | `Scripture`) + `Queue & Session Library` toggle badge (showing count).
- **Center:** Live Audio Input device selector, Channel (`Mix` / `Ch 1..4`), live VU meter, Whisper model status, and quick **Listen On/Off** button.
- **Right:** `NDI` status badge (Active / Tally On-Program / Missing SDK), **Output Background** quick selector (`Alpha` / `Chroma` / `Solid`), and **Blank Output (`Esc`)** button.

Switching between **Home ↔ Worship ↔ Scripture** never stops `NdiSender` and never tears down a loaded `WhisperContext` unless the user changes the model or device.

### 3.3 First Screen: Two-Card Launch Interface
When Beacon opens, the main canvas renders **one row, two equal-height columns** (two large interactive cards side-by-side), inspired by PewBeam's clarity:

1. **Left Card — Worship Lyrics**
   - Clear title, short subtitle (*"Lower-third & full-screen worship cards with live song following"*), status summary (e.g. loaded song / queue items), and primary action button (`Open Worship`).
   - Quick secondary links: `Paste Lyrics`, `Search Song`, or jump straight to a queued song.
2. **Right Card — Word-Based Scripture Release**
   - Clear title, short subtitle (*"Listen live, detect spoken citations & quoted verses, and auto-release to NDI"*), active output translation badge (e.g., `KJV` / `TPT`), loaded Bible count, and primary action button (`Open Scripture` or `Open & Start Listening`).
   - Quick secondary link: `Import Bible Translation` / `Manual Lookup`.
3. **Optional Compact Strip Below Cards:** Quick-jump pills for items already in the **Service Queue** or **Session Library** (if non-empty).

### 3.4 Worship Lyrics Workspace (Ours + PewBeam-Style Mix)
- **Layout Mode Toggle (Per-Mode Saved):** Segmented two-button control: `[ Lower Third | Full View ]`.
- **Input Tabs:**
  - `Paste / Edit` (existing rich-text editor + clipboard paste + formatting toolbar)
  - `Search Web` (existing LRCLib search + Whisper-based song discovery)
  - `Queue / Session` (pick from Service Queue or active-session used songs)
- **PewBeam-Style "Follow Singers" Toggle:**
  - When enabled while a song's cards are loaded, the audio listener switches to `SongFollow` mode.
  - Instead of hitting the web API, it matches live Whisper transcripts **locally against the current song's card deck** (preferring `current + 1`, `current + 2`, then any Chorus/Bridge/Verse repeat).
  - Automatically advances `active_index` and pushes to NDI when confidence is high, while always allowing manual `↑ / ↓` or mouse clicks to override immediately.
- **Formatting & Export:** Preserve rich-text styling (`CharStyle`), `TextCase`, `TextAlign`, font picker, `Custom` / `AutoCard` / `UniformSong` sizing, and clipboard copy.

### 3.5 Scripture Release Workspace
- **Top Control Strip:**
  - Segmented layout toggle: `[ Lower Third | Full View ]` (independent of Worship's choice!).
  - **Output Translation** dropdown (lists all local installed translations, e.g., `KJV`, `WEB`, `ASV`, `BBE`, plus any user-imported `TPT`, `NKJV`, `NIV`, `ESV`, `NLT`).
  - **Auto-Release** toggle (default **ON**, conservative gate) + **Listen** button.
  - **`+ Bibles` / Import** button to manage/import local Bible files.
- **Left / Main Control Pane:**
  - **Manual Override / Search Bar:** Instant lookup by reference (`"Jn 3:16"`, `"Rom 8:28-30"`, `"Ps 23"`) or keywords (`"shepherd shall not want"`). Pressing `Enter` pushes live immediately.
  - **Live Speech Feed:** Real-time scrolling transcript snippet + indicator (`Listening...`, `Matched citation`, `Matched words (94%)`, `Low confidence — held in suggestions`).
  - **Runner-Up & Suggestions List:** Ranked top 3–5 candidate verses with reference, preview snippet, confidence badge, and 1-click **`Go Live`** + **`+ Queue`** buttons.
- **Right / Output & Navigation Pane:**
  - **16:9 Live Preview Stage:** Accurately mirrors `Lower Third` or `Full View` with reference badge/header and `Blank` state.
  - **Active Verse Deck & Chapter Stepper:**
    - `◀ Prev Verse` | `Current Reference` (with `1/2`, `2/2` sub-card controls if a very long verse paginated) | `Next Verse ▶`.
    - `Add to Queue` button (snapshots the verse/range into the Service Queue).

### 3.6 Service Queue & Active-Session Used Library
Both are accessible via a clean collapsible side/tabbed drawer (`Queue | Used This Session`):

1. **Service Queue (Run-of-Show)**
   - Ordered list of `QueueItem`:
     - `Lyrics { id, title, raw_text, styled_runs, layout_override }`
     - `Scripture { id, reference, translation_id, range }`
   - Actions: Add current lyrics/scripture to queue, reorder (`Up`/`Down` or drag), click to load & jump to mode, remove, clear.
   - *(Note: Service Queue can be kept in memory during the session, with optional future export/save if desired, whereas the Used Library below is strictly session-only.)*
2. **Active-Session Used Library (Strictly Ephemeral / In-Memory Only)**
   - **Behavior:** Automatically records every song (when pushed live / activated) and every scripture (when released to NDI) into an in-memory `SessionLibrary`:
     - `used_lyrics: Vec<UsedLyricsEntry>` (deduplicated/updated timestamp by normalized title + content hash)
     - `used_scriptures: Vec<UsedScriptureEntry>` (deduplicated/updated timestamp by canonical `(BookId, chapter, start_verse..=end_verse, translation_id)`)
   - **Lifecycle Guarantee:** **Never persisted to disk.** Lives purely inside `BeaconApp` runtime state; when Beacon exits, it is completely discarded.
   - **Operator Benefit:** If the worship leader returns to a song sung 20 minutes ago, or the pastor revisits *"that verse from earlier"*, the operator clicks it once in `Used This Session` to recall and project it instantly.

---

## 4. Word-Based Scripture Engine (`src/bible/` & `src/scripture/`)

### 4.1 Copyright-Clean Local Storage Architecture
- **Pre-Bundled Public Domain Translations:** Ship `KJV`, `BSB` (Berean Standard Bible), `ASV` (American Standard Version), and `BBE` (Bible in Basic English) directly with Beacon as compressed `.beaconbible.gz` assets so the app works immediately offline with zero setup.
- **User-Supplied Local Imports (Including `TPT`, `NKJV`, `NIV`, `ESV`, `NLT`, `AMP`, `MSG`, etc.):**
  - Copyrighted translations cannot be legally redistributed inside the app package.
  - Instead, Beacon provides a **Local Bible Importer** storing converted Bibles under `<app_data>/beacon/bibles/<id>.beaconbible` (or a single local SQLite/compact binary store).
  - **Supported Import Formats:**
    1. **JSON** (common flat/nested book→chapter→verse schemas)
    2. **Zefania XML** (`.xml` — widely used by OpenLP / church tools)
    3. **OSIS XML** (`.xml`)
    4. **USFM** (`.usfm` / `.sfm` folder)
    5. **SQLite** (OpenLP / standard `verses(book, chapter, verse, text)` table auto-detection)
  - Once imported, `TPT` (or any other translation) is **100% local**, indexed identically to bundled translations, and selectable as the output translation.

### 4.2 Canonical Coordinate System
Every verse across every translation maps to one canonical key:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VerseRef {
    pub book: BookId,    // 0..65 (Genesis..Revelation)
    pub chapter: u16,    // 1-based
    pub verse: u16,      // 1-based
}
```
This enables **cross-translation matching**: Beacon indexes **all locally installed translations simultaneously** and maps any match back to `VerseRef`, then displays the verse in the user's chosen **Output Translation** (e.g., pastor quotes NIV/KJV wording → screen renders `TPT` or `KJV` seamlessly).

### 4.3 Fast In-Memory Indexing (< 3 ms per query)
A full Bible has ~31,102 verses (~4.5 MB text). Indexing 3–6 local translations in RAM takes ~15–30 MB total:

1. **Text Normalization Pipeline:**
   - Lowercase, strip punctuation, normalize apostrophes/hyphens.
   - Normalize archaic English variants into a secondary index token form (`thee`/`thou`/`ye` → `you`, `thy`/`thine` → `your`, `hath` → `has`, `saith` → `says`, `art` → `are`, `unto` → `to`, `shall` → `will`) so KJV and modern translations reinforce each other.
2. **Inverted Indexes (Built once at startup / import in < 150 ms):**
   - **Token Index + IDF Weights:** `token -> Vec<VerseEntryId>` with inverse document frequency so rare words (`"prosper"`, `"shepherd"`, `"melchizedek"`, `"mustard"`) carry high weight while stopwords (`"the"`, `"and"`, `"of"`, `"lord"`, `"god"`) carry low weight.
   - **Bigram & Trigram Index:** `hash(w1, w2)` and `hash(w1, w2, w3)` → `Vec<VerseEntryId>`. A single rare 3-gram like `"weapon formed against"` narrows 31,102 verses down to 1–2 candidates in microseconds.

### 4.4 Three-Stage Matching Pipeline

#### Stage 1: Explicit Reference Parser (`src/scripture/reference.rs`)
Handles noisy Whisper transcripts of spoken citations:
- **Spoken Number Normalization:** Convert word numbers (`"one"`..`"hundred fifty"`, `"three sixteen"` → `3:16`, `"twenty-three one"` → `23:1`, `"first"`/`"1st"`, `"second"`/`"2nd"`, `"third"`/`"3rd"`).
- **Book Alias & Phonetic/Fuzzy Table:** Map all 66 books plus common spoken variations (`"Psalms"`/`"Psalm"`, `"Revelations"` → `Revelation`, `"Songs"`/`"Song of Songs"` → `Song of Solomon`, `"Acts of the Apostles"` → `Acts`) + bounded Damerau-Levenshtein distance (≤ 2 edits for long names) so Whisper typos like `"Habakuk"`, `"Zephania"`, `"Philemon"` still resolve cleanly.
- **Range & Ambiguity Handling:**
  - Support `"verses 4 to 7"` / `"4 through 7"`.
  - Support ambiguous spoken pairs like `"Genesis one twenty-seven"` (`1:27` vs `1:2-7` — prefer `1:27` when verse 27 exists, keep `1:2-7` as runner-up).
- **Settle Window (~300 ms):** If Whisper emits `"Romans chapter 8"` without a verse yet, hold briefly (~300 ms) to catch `"verse 28"` before defaulting to `Romans 8:1`.

#### Stage 2: Word-Based Lexical & Order-Aware Scorer (`src/scripture/matcher.rs`)
When no explicit reference is found (or alongside it):
1. Extract normalized tokens + bigrams/trigrams from the latest transcript window (and sub-windows of the trailing 6–14 words so earlier preamble speech does not dilute the quote).
2. Retrieve top ~40 candidate verses via bigram/trigram + IDF-weighted token accumulation.
3. Re-score top 40 with **order-preserving subsequence alignment**:
   - Rewards words appearing in the right relative order, even if the speaker skips filler words or substitutes a pronoun (`"me"` vs `"us"` / `"thee"`).
   - Penalizes short generic overlaps (e.g., `"in the beginning"` alone without `"God created"` or `"was the Word"`).

#### Stage 3: Sequential Context Booster
- Track `last_released: Option<VerseRef>` and timestamp.
- Within ~90 seconds of releasing a verse `(B, C, V)`, add a strong prior boost to `(B, C, V+1)` and `(B, C, V+2)` (and mild boost to `(B, C, *)`).
- Result: when a pastor reads a passage continuously, each subsequent verse locks on after just 3–5 words.

### 4.5 Conservative Auto-Release Decision Gate
Every inference cycle produces a `MatchDecision`:

```rust
pub enum MatchDecision {
    AutoRelease {
        primary: ScriptureCandidate,
        runners_up: Vec<ScriptureCandidate>,
    },
    SuggestOnly {
        candidates: Vec<ScriptureCandidate>, // Never auto-pushes to NDI
    },
    NoMatch,
}
```

**Auto-Release Rules (ALL must hold):**
1. **Explicit Citation Rule:** Valid `Book + Chapter + Verse` parsed (and settle timer elapsed), **OR**
2. **Word-Based High-Confidence Rule:**
   - Matched distinct non-stopword tokens `>= 5` (or `>= 4` if at least one rare trigram matches *and* sequential context is active), **AND**
   - `primary.confidence >= AUTO_RELEASE_CONFIDENCE` (e.g. `0.82`, tunable), **AND**
   - `primary.confidence - second.confidence >= MIN_CONFIDENCE_MARGIN` (e.g. `0.14`) — except when `primary` and `second` differ *only* by sequential next-verse tie-break, **AND**
   - Anti-jitter: do not auto-re-trigger the currently live verse or ping-pong within `1.5s` unless an explicit new citation is spoken.

If any rule fails, emit `SuggestOnly` so the operator sees the best guesses instantly without risking a wrong flash on screen.

---

## 5. Low-Latency Audio & Whisper Engine (`src/audio/`)

Currently `src/audio/mod.rs` uses `WINDOW_SECONDS = 6`, `MIN_NEW_SAMPLES = 2s`, and `MAX_WAIT_WITHOUT_NEW_CHUNKS = 2600 ms`, which creates a 2.5–3.5 s lag before text even reaches search.

### Upgrades for Speed & Accuracy
1. **Faster Rolling Cadence:**
   - Reduce `MIN_NEW_SAMPLES` to `~0.5 s` (`8_000` samples at 16 kHz) and inference interval to `450–600 ms` with a `4 s` rolling window (`64_000` samples) for `ScriptureListen` / `SongFollow`.
   - Use Metal GPU on macOS (`cfg!(target_os = "macos")`, already enabled in `Cargo.toml`) and keep thread count tuned (`min(4)` or configurable).
2. **Lightweight Voice-Activity Endpointing:**
   - Keep `has_voice_energy` gate (and add zero-crossing / short-tail energy check) so silence skips Whisper immediately.
   - When speech pauses briefly (`~250 ms` dip), trigger an immediate inference pass instead of waiting for the next timer tick.
3. **Mode-Specific Whisper `initial_prompt`:**
   - In `ScriptureListen` mode, pass `params.set_initial_prompt(...)` with a concise vocabulary primer containing tricky Bible books & terms (*"Genesis, Exodus, Leviticus, Deuteronomy, Psalms, Ecclesiastes, Habakkuk, Zephaniah, Haggai, Zechariah, Malachi, Matthew, Corinthians, Galatians, Ephesians, Philippians, Colossians, Thessalonians, Philemon, Revelation, chapter, verse."*).
   - In `SongFollow` mode, seed `initial_prompt` with the active song's title and key chorus words!
4. **Worship "Follow Singers" Matcher (`src/worship/follow.rs`):**
   - Tokenizes each `StyledCard` of the active song (plus merged adjacent-card boundary tokens for smooth transitions).
   - Scores the live transcript against every card using token overlap + bigram match, applying a smooth forward bias (`active_index + 1`, `active_index + 2`) and chorus-return awareness.
   - Auto-advances only when confidence exceeds threshold and beats the current card cleanly.

---

## 6. Renderer & Visual Layout Upgrades (`src/renderer.rs`, `src/ui/preview.rs`)

### 6.1 `DisplayLayout` (Per-Mode Independent)
Extend `RenderSettings` with:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayLayout {
    #[default]
    LowerThird,
    FullView,
}
```
Store separate `RenderSettings` (or separate `layout` + typography presets) for **Worship** and **Scripture**, so changing Scripture to `FullView` never alters Worship's `LowerThird` setting.

### 6.2 `FullView` Rendering Behavior
- **Safe Frame Area:** Center content vertically & horizontally within an inner safe box (e.g. `82%` frame width × `76%` frame height, respecting `TextAlign` inside that box or defaulting to `Center` for FullView).
- **Background Modes:**
  - `Alpha`: Transparent frame, crisp glyphs (with optional subtle drop-shadow/outline toggle later for readability over bright stage cameras).
  - `Chroma`: `#FF00FF` full frame.
  - `Solid`: Centered rounded card box behind the verse/lyric block (or full-frame backdrop when opacity = 1.0 / full-bleed toggle).

### 6.3 Scripture Card Formatting & "Never Too Small" Auto-Shrink
A scripture card renders two parts via explicit `StyledCard.citation: Option<String>` (keeping `Card.label` reserved for Worship section tags like `"Verse 1"`):
1. **Body Lines:** The verse text.
2. **Citation Tag:** e.g., `John 3:16 (TPT)` or `Romans 8:28 · KJV`, rendered slightly smaller/styled cleanly above (in `FullView`) or pinned right above/beside the text (in `LowerThird`).

**Font Fitting & Readable Floor:**
- Extend `SizingMode::AutoCard` with layout-aware bounds:
  - `LowerThird`: `max = 68.0`, **`min_floor = 26.0`** (configurable/tunable).
  - `FullView`: `max = 92.0`, **`min_floor = 36.0`**.
- Binary-search/step down from `max` toward `min_floor` until wrapped lines + citation fit both width and max height of the layout region.
- **Overflow Fallback (Pagination):** If a very long verse (e.g., *Esther 8:9*) or multi-verse selection (`1–5`) still exceeds the available height at `min_floor`, split cleanly on sentence/clause/word boundaries into `1/2`, `2/2` sub-cards rather than shrinking below `min_floor`.

### 6.4 Preview Parity (`src/ui/preview.rs`)
Update the egui 16:9 stage preview so it renders both `LowerThird` and `FullView` (including the scripture citation header/badge) matching the NDI `FrameRenderer` layout and proportions.

---

## 7. Proposed Module Layout

```text
src/
├── main.rs                  # CLI + Beacon GUI entrypoint
├── lib.rs
├── app_state.rs             # Shared NDI, Audio, Queue, SessionLibrary, Mode routing
├── bible/
│   ├── mod.rs               # Translation registry, startup loader, storage paths
│   ├── canon.rs             # 66 books, BookId, VerseRef, spoken aliases & phonetics
│   ├── corpus.rs            # Compact local binary/SQLite store + bundled public-domain data
│   └── importer.rs          # JSON, Zefania XML, OSIS XML, USFM, SQLite importers
├── scripture/
│   ├── mod.rs               # High-level ScriptureEngine API
│   ├── index.rs             # Cross-translation token/bigram/trigram inverted index + IDF
│   ├── reference.rs         # Spoken number parser + fuzzy citation extractor + settle logic
│   ├── matcher.rs           # Subsequence scoring + sequential context + confidence gate
│   └── paginator.rs         # Smart verse splitting only when exceeding min readable floor
├── worship/
│   ├── mod.rs               # Worship deck orchestration
│   └── follow.rs            # PewBeam-style live "Follow Singers" card tracker
├── queue.rs                 # ServiceQueue + SessionLibrary (strictly in-memory!)
├── audio/
│   ├── mod.rs               # Low-latency Whisper loop (ScriptureListen / SongFollow / SongDiscovery)
│   ├── capture.rs           # Existing cpal 16 kHz ring buffer
│   └── model.rs             # Whisper GGML manager (check beacon + legacy lyrics-ndi model dirs)
├── renderer.rs              # LowerThird + FullView + Scripture citation + min-floor AutoCard
├── ndi.rs                   # Shared persistent NdiSender
├── sorter.rs / style.rs / fonts.rs / search.rs / exporter.rs / icons.rs
└── ui/
    ├── mod.rs               # Persistent shell + Home 2-card launcher + keyboard shortcuts
    ├── home.rs              # Single-row, two-column big cards (Worship | Scripture)
    ├── worship.rs           # Refactored editor/search/follow/preview workspace
    ├── scripture.rs         # Live listener, auto-release feed, runner-ups, manual lookup, preview
    ├── queue_drawer.rs      # Service Queue + Active-Session Used Library panel
    ├── bible_modal.rs       # Local Bible manager & file importer UI
    └── toolbar.rs           # Shared styling / layout / NDI / background controls
```

---

## 8. Phased Build Roadmap

### Phase 1 — Rebrand Shell, Two-Card Home & Layout Foundation
**Goal:** Establish Beacon's architecture without breaking existing Worship Lyrics functionality.
- [ ] Rebrand window title, NDI default sender (`Beacon Output`), and data path helpers (with fallback read to `lyrics-ndi/models`).
- [ ] Refactor `LyricsApp` into `BeaconApp` with shared `NdiSender`, `FrameRenderer`, and `AudioListener` slot, plus `ActiveScreen::{Home, Worship, Scripture}`.
- [ ] Build the **Home Screen**: single-row, 2-column big cards (`Worship Lyrics` | `Scripture Release`) + persistent status bar (`Audio` | `NDI` | `Blank` | `Queue/Session`).
- [ ] Add `DisplayLayout::{LowerThird, FullView}` per mode + segmented two-button group `[ Lower Third | Full View ]` in Worship and Scripture toolbars.
- [ ] Implement `FullView` layout and readable minimum font floor in `src/renderer.rs` + matching preview in `src/ui/preview.rs`.
- **Verification:** `cargo test` passes; Worship mode works end-to-end in both `Lower Third` and `Full View` over NDI.

### Phase 2 — Local Bible Corpus, Importers & Fast Scripture Engine
**Goal:** Sub-3ms offline scripture lookup across bundled & imported translations (including user-supplied `TPT`).
- [ ] Implement `src/bible/canon.rs` (all 66 books, `VerseRef`, aliases, ordinals, fuzzy book matching).
- [ ] Bundle public-domain translations (`KJV`, `WEB`, `ASV`, `BBE`) in compact local format + build `src/bible/corpus.rs`.
- [ ] Build `src/bible/importer.rs` + `bible_modal.rs` supporting `JSON`, `Zefania XML`, `OSIS XML`, `USFM`, and `SQLite`, enabling 1-click local import of `TPT`, `NKJV`, `NIV`, `ESV`, `NLT`, etc.
- [ ] Build `src/scripture/index.rs`, `reference.rs`, `matcher.rs`, and `paginator.rs`.
- [ ] Build `src/ui/scripture.rs` with manual reference/keyword search, `[ Lower Third | Full View ]`, translation switcher, verse stepper (`◀ / ▶`), and citation rendering in `FrameRenderer`.
- **Verification:** Unit & benchmark tests covering:
  - Spoken citations (*"First Corinthians thirteen four"*, *"John three sixteen"*, *"Habakkuk 2 2"*, *"Psalms 23 1"*).
  - Unannounced word quotes across translations (quoting KJV/NIV wording while output is set to another translation).
  - Casual speech rejection tests (ensure *"in the beginning of my talk"* or *"God is good"* returns `SuggestOnly` / `NoMatch`, never `AutoRelease`).
  - Long-verse shrinking + pagination boundary tests (`Esther 8:9`, multi-verse ranges).

### Phase 3 — Live Audio Loop, Conservative Auto-Release & Worship Follow
**Goal:** Real-time microphone/soundboard listening for both Scripture Release and Worship Song Following.
- [ ] Upgrade `src/audio/mod.rs` to ~450–600 ms cadence, VAD endpoint trigger, and mode-aware `initial_prompt`.
- [ ] Wire `ScriptureListen` mode to `ScriptureEngine` with the 300 ms citation settle window, sequential chapter lock, **Auto-Release** toggle, and live **Runner-Up** strip + `Esc` instant blank/undo.
- [ ] Implement `src/worship/follow.rs` and wire **Follow Singers** toggle in Worship mode so loaded song cards auto-advance on live vocals (handling chorus/bridge repeats).
- **Verification:** Audio unit tests + simulated transcript stream tests verifying `< 5 ms` matching latency and zero false auto-releases on sermon-style filler sentences.

### Phase 4 — Service Queue, Session-Only Used Library & Packaging
**Goal:** Complete Sunday operator workflow + release packaging.
- [ ] Implement `src/queue.rs`:
  - `ServiceQueue` for pre-planned/queued songs and scriptures.
  - `SessionLibrary` storing every used lyric song and released scripture **strictly in memory for the active session** (verified: nothing written to disk, cleared on exit).
- [ ] Build `src/ui/queue_drawer.rs` + Home quick-access pills.
- [ ] Optional `.pro` / `.sng` / ChordPro / plain-text song import into Worship & Queue.
- [ ] Update package names, icons, and installers (`Cargo.toml`, `wix/main.wxs`, `installer/`), plus comprehensive end-to-end rehearsal check.

---

## 9. Acceptance Criteria Checklist (Definition of Done)

- [ ] App launches cleanly into a **1-row, 2-column Home screen** (`Worship Lyrics` | `Scripture Release`) with persistent Audio & NDI status.
- [ ] Both Worship and Scripture expose an independent **`[ Lower Third | Full View ]`** segmented control, reflected identically in the UI preview and 1920×1080 NDI output.
- [ ] Long verses shrink smoothly to fit the card and stop at a readable minimum font size, auto-paginating only when strictly necessary.
- [ ] Bundled public-domain Bibles work offline immediately; local importer ingests user-provided translations (including `TPT`) into the local store and indexes them for cross-translation word matching.
- [ ] Word-based scripture listener auto-releases quickly when confidence + margin gates pass, holds ambiguous/casual speech out of NDI, and always displays runner-ups for 1-click override.
- [ ] Worship mode supports both our existing card workflow and PewBeam-style live **Follow Singers** auto-advancing.
- [ ] Service Queue holds planned songs & scriptures; Active-Session Library tracks used lyrics & scriptures **in RAM only** and disappears when Beacon closes.
- [ ] `cargo test` passes across all unit and integration suites with zero warnings/regressions.
