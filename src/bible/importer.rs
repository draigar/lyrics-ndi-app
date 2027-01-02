use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use quick_xml::Reader;
use quick_xml::events::Event;
use regex::Regex;
use rusqlite::Connection;
use serde_json::Value;

use super::canon::{BookId, VerseRef, resolve_book_name};
use super::corpus::BibleTranslation;

static USFM_FOOTNOTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\\(?:f|x)\s.*?\\(?:f|x)\*").unwrap());
static USFM_INLINE_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\[a-zA-Z0-9+]+\*?\s*").unwrap());
static BRACE_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").unwrap());
static MULTI_WS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

fn clean_verse_text(raw: &str) -> String {
    let no_braces = BRACE_TAG_RE.replace_all(raw, " ");
    let no_pilcrow = no_braces.replace(['¶', '\u{00A0}', '\t', '\r', '\n'], " ");
    MULTI_WS_RE.replace_all(no_pilcrow.trim(), " ").into_owned()
}

fn clean_usfm_text(raw: &str) -> String {
    let no_fn = USFM_FOOTNOTE_RE.replace_all(raw, " ");
    let no_tags = USFM_INLINE_TAG_RE.replace_all(&no_fn, " ");
    clean_verse_text(&no_tags)
}

/// Auto-detect format (`.beaconbible.gz`, JSON, Zefania XML, OSIS XML, USFM file/folder, SQLite)
/// and import a local Bible file into a `BibleTranslation`.
pub fn import_bible_from_path(
    path: &Path,
    custom_id: Option<&str>,
    custom_name: Option<&str>,
) -> Result<BibleTranslation, String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }

    let mut translation = if path.is_dir() {
        import_usfm_directory(path)?
    } else {
        let lower_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if lower_name.ends_with(".beaconbible.gz") {
            BibleTranslation::load_file(path, false)?
        } else if matches!(ext.as_str(), "sqlite" | "sqlite3" | "db") {
            import_sqlite(path)?
        } else if matches!(ext.as_str(), "usfm" | "sfm") {
            let text = fs::read_to_string(path)
                .map_err(|e| format!("Failed to read USFM file ({}): {e}", path.display()))?;
            import_usfm_str(&text, stem_id(path))?
        } else if ext == "xml" || ext == "osis" {
            let xml = fs::read_to_string(path)
                .map_err(|e| format!("Failed to read XML file ({}): {e}", path.display()))?;
            import_xml_str(&xml, stem_id(path))?
        } else if ext == "json" {
            let json = fs::read_to_string(path)
                .map_err(|e| format!("Failed to read JSON file ({}): {e}", path.display()))?;
            import_json_str(&json, stem_id(path))?
        } else {
            // Content sniff fallback
            let bytes = fs::read(path)
                .map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
            if bytes.starts_with(b"SQLite format 3\0") {
                import_sqlite(path)?
            } else {
                let text = String::from_utf8_lossy(&bytes);
                let trimmed = text.trim_start_matches('\u{feff}').trim_start();
                if trimmed.starts_with('{') || trimmed.starts_with('[') {
                    import_json_str(trimmed, stem_id(path))?
                } else if trimmed.starts_with('<') {
                    import_xml_str(trimmed, stem_id(path))?
                } else if trimmed.contains("\\id ") || trimmed.contains("\\v ") {
                    import_usfm_str(trimmed, stem_id(path))?
                } else {
                    return Err(format!(
                        "Unsupported Bible format for '{}'. Supported: JSON, Zefania XML, OSIS XML, USFM/SFM, SQLite.",
                        path.display()
                    ));
                }
            }
        }
    };

    if let Some(cid) = custom_id.map(str::trim).filter(|s| !s.is_empty()) {
        translation.id = cid.to_ascii_uppercase();
    }
    if let Some(cname) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
        translation.name = cname.to_string();
    }
    if translation.id.trim().is_empty() {
        translation.id = stem_id(path);
    }
    if translation.name.trim().is_empty() {
        translation.name = translation.id.clone();
    }
    translation.bundled = false;

    if translation.verses.is_empty() {
        return Err("No valid verses were found in the selected Bible file.".into());
    }
    Ok(translation)
}

fn stem_id(path: &Path) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("CUSTOM");
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .collect();
    if clean.is_empty() {
        "CUSTOM".into()
    } else {
        clean.to_ascii_uppercase()
    }
}

/// Parse JSON Bibles across 3 common schemas:
/// 1. Scrollmapper: `{ translation, books: [{ name, chapters: [{ chapter, verses: [{ verse, text }] }] }] }`
/// 2. Thiagobodruk: `[{ abbrev, name, chapters: [["verse 1", "verse 2"], ...] }]`
/// 3. Flat array: `[{ book, chapter, verse, text }]`
pub fn import_json_str(raw: &str, fallback_id: String) -> Result<BibleTranslation, String> {
    let cleaned = raw.trim_start_matches('\u{feff}');
    let value: Value =
        serde_json::from_str(cleaned).map_err(|e| format!("Invalid JSON Bible file: {e}"))?;

    let mut verses = BTreeMap::new();
    let mut name = String::new();

    if let Some(obj) = value.as_object() {
        if let Some(tr) = obj.get("translation").and_then(Value::as_str) {
            name = tr.trim().to_string();
        } else if let Some(tr) = obj.get("name").and_then(Value::as_str) {
            name = tr.trim().to_string();
        }
        if let Some(books) = obj.get("books").and_then(Value::as_array) {
            for (b_idx, book_val) in books.iter().enumerate() {
                let bname = book_val
                    .get("name")
                    .or_else(|| book_val.get("book"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let book_id = resolve_book_name(bname).or_else(|| BookId::new(b_idx as u8));
                let Some(book_id) = book_id else {
                    continue;
                };
                if let Some(chapters) = book_val.get("chapters").and_then(Value::as_array) {
                    parse_json_chapters(book_id, chapters, &mut verses);
                }
            }
        } else if let Some(flat) = obj.get("verses").and_then(Value::as_array) {
            parse_json_flat_verses(flat, &mut verses);
        }
    } else if let Some(arr) = value.as_array() {
        // Detect flat vs thiagobodruk
        let is_flat = arr
            .first()
            .and_then(Value::as_object)
            .is_some_and(|o| o.contains_key("verse") && o.contains_key("chapter"));
        if is_flat {
            parse_json_flat_verses(arr, &mut verses);
        } else {
            for (b_idx, book_val) in arr.iter().enumerate() {
                let bname = book_val
                    .get("name")
                    .or_else(|| book_val.get("abbrev"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let book_id = resolve_book_name(bname).or_else(|| BookId::new(b_idx as u8));
                let Some(book_id) = book_id else {
                    continue;
                };
                if let Some(chapters) = book_val.get("chapters").and_then(Value::as_array) {
                    parse_json_chapters(book_id, chapters, &mut verses);
                }
            }
        }
    }

    if verses.is_empty() {
        return Err("Unrecognized JSON Bible schema (expected books/chapters/verses or flat verse array).".into());
    }
    Ok(BibleTranslation {
        id: fallback_id.clone(),
        name: if name.is_empty() { fallback_id } else { name },
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

fn parse_json_chapters(book: BookId, chapters: &[Value], out: &mut BTreeMap<VerseRef, String>) {
    for (c_idx, chap_val) in chapters.iter().enumerate() {
        if let Some(chap_arr) = chap_val.as_array() {
            // thiagobodruk format: array of verse strings
            let cnum = (c_idx + 1) as u16;
            for (v_idx, v_val) in chap_arr.iter().enumerate() {
                if let Some(s) = v_val.as_str() {
                    let text = clean_verse_text(s);
                    if !text.is_empty() {
                        out.insert(VerseRef::new(book, cnum, (v_idx + 1) as u16), text);
                    }
                }
            }
        } else if let Some(obj) = chap_val.as_object() {
            let cnum = obj
                .get("chapter")
                .and_then(val_to_u16)
                .unwrap_or((c_idx + 1) as u16);
            if let Some(vs) = obj.get("verses").and_then(Value::as_array) {
                for (v_idx, v_val) in vs.iter().enumerate() {
                    if let Some(vobj) = v_val.as_object() {
                        let vnum = vobj
                            .get("verse")
                            .and_then(val_to_u16)
                            .unwrap_or((v_idx + 1) as u16);
                        if let Some(txt) = vobj.get("text").and_then(Value::as_str) {
                            let text = clean_verse_text(txt);
                            if !text.is_empty() {
                                out.insert(VerseRef::new(book, cnum, vnum), text);
                            }
                        }
                    } else if let Some(s) = v_val.as_str() {
                        let text = clean_verse_text(s);
                        if !text.is_empty() {
                            out.insert(VerseRef::new(book, cnum, (v_idx + 1) as u16), text);
                        }
                    }
                }
            }
        }
    }
}

fn parse_json_flat_verses(arr: &[Value], out: &mut BTreeMap<VerseRef, String>) {
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let book_id = obj.get("book_name").or_else(|| obj.get("book")).and_then(|v| {
            if let Some(s) = v.as_str() {
                resolve_book_name(s)
            } else {
                val_to_u16(v).and_then(|n| BookId::new((n.saturating_sub(1)) as u8))
            }
        });
        let (Some(book), Some(ch), Some(vn), Some(raw_txt)) = (
            book_id,
            obj.get("chapter").and_then(val_to_u16),
            obj.get("verse").and_then(val_to_u16),
            obj.get("text").and_then(Value::as_str),
        ) else {
            continue;
        };
        let text = clean_verse_text(raw_txt);
        if !text.is_empty() {
            out.insert(VerseRef::new(book, ch, vn), text);
        }
    }
}

fn val_to_u16(v: &Value) -> Option<u16> {
    if let Some(n) = v.as_u64() {
        u16::try_from(n).ok()
    } else if let Some(s) = v.as_str() {
        s.trim().parse::<u16>().ok()
    } else {
        None
    }
}

/// Auto-detect Zefania XML vs OSIS XML and parse verses.
pub fn import_xml_str(xml: &str, fallback_id: String) -> Result<BibleTranslation, String> {
    let lower = xml.to_ascii_lowercase();
    if lower.contains("<xmlbible") || lower.contains("<biblebook") {
        import_zefania_xml(xml, fallback_id)
    } else if lower.contains("<osis") || lower.contains("osisid=") {
        import_osis_xml(xml, fallback_id)
    } else {
        Err("Unrecognized XML Bible format (expected Zefania XMLBIBLE or OSIS XML).".into())
    }
}

fn import_zefania_xml(xml: &str, fallback_id: String) -> Result<BibleTranslation, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut verses = BTreeMap::new();
    let mut cur_book: Option<BookId> = None;
    let mut cur_chap: u16 = 0;
    let mut cur_verse: u16 = 0;
    let mut in_verse = false;
    let mut buf_text = String::new();
    let mut bible_name = String::new();
    let mut in_title = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_uppercase();
                match tag.as_str() {
                    "XMLBIBLE" => {
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                            if k == "biblename"
                                && let Ok(v) = attr.unescape_value()
                            {
                                bible_name = v.trim().to_string();
                            }
                        }
                    }
                    "TITLE" if bible_name.is_empty() => in_title = true,
                    "BIBLEBOOK" => {
                        let mut bnum: Option<u8> = None;
                        let mut bname: Option<String> = None;
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                            if let Ok(v) = attr.unescape_value() {
                                if k == "bnumber" {
                                    bnum = v.trim().parse::<u8>().ok();
                                } else if k == "bname" || k == "bsname" {
                                    bname = Some(v.trim().to_string());
                                }
                            }
                        }
                        cur_book = bname
                            .as_deref()
                            .and_then(resolve_book_name)
                            .or_else(|| bnum.and_then(|n| BookId::new(n.saturating_sub(1))));
                    }
                    "CHAPTER" => {
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                            if k == "cnumber"
                                && let Ok(v) = attr.unescape_value()
                            {
                                cur_chap = v.trim().parse::<u16>().unwrap_or(0);
                            }
                        }
                    }
                    "VERS" => {
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                            if k == "vnumber"
                                && let Ok(v) = attr.unescape_value()
                            {
                                cur_verse = v.trim().parse::<u16>().unwrap_or(0);
                            }
                        }
                        in_verse = true;
                        buf_text.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    if in_verse {
                        buf_text.push_str(&t);
                    } else if in_title {
                        bible_name.push_str(t.trim());
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_uppercase();
                match tag.as_str() {
                    "TITLE" => in_title = false,
                    "VERS" => {
                        in_verse = false;
                        if let Some(book) = cur_book
                            && cur_chap > 0
                            && cur_verse > 0
                        {
                            let text = clean_verse_text(&buf_text);
                            if !text.is_empty() {
                                verses.insert(VerseRef::new(book, cur_chap, cur_verse), text);
                            }
                        }
                        buf_text.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Zefania XML parse error: {e}")),
            _ => {}
        }
    }

    if verses.is_empty() {
        return Err("No verses found in Zefania XML file.".into());
    }
    Ok(BibleTranslation {
        id: fallback_id.clone(),
        name: if bible_name.is_empty() {
            fallback_id
        } else {
            bible_name
        },
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

fn import_osis_xml(xml: &str, fallback_id: String) -> Result<BibleTranslation, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut verses = BTreeMap::new();
    let mut active_ref: Option<VerseRef> = None;
    let mut buf_text = String::new();
    let mut bible_name = String::new();
    let mut skip_note_depth = 0usize;

    let flush = |active: &mut Option<VerseRef>, buf: &mut String, out: &mut BTreeMap<VerseRef, String>| {
        if let Some(vref) = active.take() {
            let text = clean_verse_text(buf);
            if !text.is_empty() {
                out.insert(vref, text);
            }
        }
        buf.clear();
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if tag == "note" || tag == "title" {
                    skip_note_depth += 1;
                } else if tag == "verse" {
                    for attr in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                        if k == "osisid"
                            && let Ok(v) = attr.unescape_value()
                            && let Some(vref) = parse_osis_id(&v)
                        {
                            flush(&mut active_ref, &mut buf_text, &mut verses);
                            active_ref = Some(vref);
                        }
                    }
                } else if tag == "osiswork" && bible_name.is_empty() {
                    for attr in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                        if k == "osiswork"
                            && let Ok(v) = attr.unescape_value()
                        {
                            bible_name = v.trim().to_string();
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if tag == "verse" {
                    let mut osis_id = None;
                    let mut has_eid = false;
                    for attr in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
                        if let Ok(v) = attr.unescape_value() {
                            if k == "osisid" {
                                osis_id = Some(v.into_owned());
                            } else if k == "eid" {
                                has_eid = true;
                            }
                        }
                    }
                    if has_eid {
                        flush(&mut active_ref, &mut buf_text, &mut verses);
                    } else if let Some(id_str) = osis_id
                        && let Some(vref) = parse_osis_id(&id_str)
                    {
                        flush(&mut active_ref, &mut buf_text, &mut verses);
                        active_ref = Some(vref);
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if skip_note_depth == 0
                    && active_ref.is_some()
                    && let Ok(t) = e.unescape()
                {
                    buf_text.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if tag == "note" || tag == "title" {
                    skip_note_depth = skip_note_depth.saturating_sub(1);
                } else if tag == "verse" {
                    flush(&mut active_ref, &mut buf_text, &mut verses);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("OSIS XML parse error: {e}")),
            _ => {}
        }
    }
    flush(&mut active_ref, &mut buf_text, &mut verses);

    if verses.is_empty() {
        return Err("No verses found in OSIS XML file.".into());
    }
    Ok(BibleTranslation {
        id: fallback_id.clone(),
        name: if bible_name.is_empty() {
            fallback_id
        } else {
            bible_name
        },
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

fn parse_osis_id(raw: &str) -> Option<VerseRef> {
    let first = raw.split_whitespace().next()?;
    let mut parts = first.split('.');
    let book_str = parts.next()?;
    let ch = parts.next()?.parse::<u16>().ok()?;
    let vn = parts.next()?.parse::<u16>().ok()?;
    let book = resolve_book_name(book_str)?;
    Some(VerseRef::new(book, ch, vn))
}

fn import_usfm_directory(dir: &Path) -> Result<BibleTranslation, String> {
    let mut verses = BTreeMap::new();
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read USFM directory ({}): {e}", dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "usfm" | "sfm")
            && let Ok(text) = fs::read_to_string(&p)
        {
            parse_usfm_into(&text, &mut verses);
        }
    }
    if verses.is_empty() {
        return Err(format!("No USFM verses found in folder '{}'.", dir.display()));
    }
    let id = stem_id(dir);
    Ok(BibleTranslation {
        id: id.clone(),
        name: id,
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

pub fn import_usfm_str(text: &str, fallback_id: String) -> Result<BibleTranslation, String> {
    let mut verses = BTreeMap::new();
    parse_usfm_into(text, &mut verses);
    if verses.is_empty() {
        return Err("No valid USFM verses found.".into());
    }
    Ok(BibleTranslation {
        id: fallback_id.clone(),
        name: fallback_id,
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

fn parse_usfm_into(text: &str, out: &mut BTreeMap<VerseRef, String>) {
    let mut cur_book: Option<BookId> = None;
    let mut cur_chap: u16 = 0;
    let mut cur_verse: u16 = 0;
    let mut verse_buf = String::new();

    let flush = |b: Option<BookId>, c: u16, v: u16, buf: &mut String, out: &mut BTreeMap<VerseRef, String>| {
        if let Some(book) = b
            && c > 0
            && v > 0
            && !buf.is_empty()
        {
            let clean = clean_usfm_text(buf);
            if !clean.is_empty() {
                out.insert(VerseRef::new(book, c, v), clean);
            }
        }
        buf.clear();
    };

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("\\id ") {
            flush(cur_book, cur_chap, cur_verse, &mut verse_buf, out);
            cur_verse = 0;
            cur_chap = 0;
            let code = rest.split_whitespace().next().unwrap_or("");
            cur_book = resolve_book_name(code);
        } else if let Some(rest) = trimmed.strip_prefix("\\c ") {
            flush(cur_book, cur_chap, cur_verse, &mut verse_buf, out);
            cur_verse = 0;
            cur_chap = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = trimmed.strip_prefix("\\v ") {
            flush(cur_book, cur_chap, cur_verse, &mut verse_buf, out);
            let mut sp = rest.splitn(2, ' ');
            let vtoken = sp.next().unwrap_or("");
            // Handle range tokens like "1-2" by taking the start verse.
            let first_num = vtoken.split('-').next().unwrap_or("");
            cur_verse = first_num.parse::<u16>().unwrap_or(0);
            if let Some(body) = sp.next() {
                verse_buf.push_str(body);
            }
        } else if trimmed.starts_with("\\p")
            || trimmed.starts_with("\\q")
            || trimmed.starts_with("\\m")
        {
            if cur_verse > 0 && let Some((_, body)) = trimmed.split_once(' ') {
                if !verse_buf.is_empty() {
                    verse_buf.push(' ');
                }
                verse_buf.push_str(body);
            }
        } else if trimmed.starts_with('\\') {
            // Skip metadata/heading markers (\h, \toc*, \mt*, \s*, etc.)
            continue;
        } else if cur_verse > 0 && !trimmed.is_empty() {
            if !verse_buf.is_empty() {
                verse_buf.push(' ');
            }
            verse_buf.push_str(trimmed);
        }
    }
    flush(cur_book, cur_chap, cur_verse, &mut verse_buf, out);
}

/// Import OpenLP / standard SQLite Bibles (`verses` + optional `books` table auto-detection).
pub fn import_sqlite(path: &Path) -> Result<BibleTranslation, String> {
    let conn = Connection::open(path)
        .map_err(|e| format!("Failed to open SQLite Bible ({}): {e}", path.display()))?;

    let mut verses = BTreeMap::new();
    let mut name = String::new();

    // Optional OpenLP metadata table
    if let Ok(mut stmt) = conn.prepare("SELECT key, value FROM metadata") {
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        if let Ok(iter) = rows {
            for row in iter.flatten() {
                if row.0.eq_ignore_ascii_case("name") && !row.1.trim().is_empty() {
                    name = row.1.trim().to_string();
                }
            }
        }
    }

    // Try OpenLP schema first: book(id, name) + verse(book_id, chapter, verse, text)
    let mut loaded = false;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT b.name, v.chapter, v.verse, v.text FROM verse v JOIN book b ON v.book_id = b.id",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u16>(1)?,
                r.get::<_, u16>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) {
            for row in rows.flatten() {
                if let Some(book) = resolve_book_name(&row.0) {
                    let clean = clean_verse_text(&row.3);
                    if !clean.is_empty() {
                        verses.insert(VerseRef::new(book, row.1, row.2), clean);
                    }
                }
            }
            loaded = !verses.is_empty();
        }
    }

    // Fallback: flat `verses(book, chapter, verse, text)` table
    if !loaded {
        let queries = [
            "SELECT book, chapter, verse, text FROM verses",
            "SELECT book_id, chapter, verse, text FROM verses",
            "SELECT b, c, v, t FROM t_kjv",
        ];
        for q in queries {
            if let Ok(mut stmt) = conn.prepare(q) {
                let rows = stmt.query_map([], |r| {
                    let book_val = r.get_ref(0)?;
                    let book_id = match book_val {
                        rusqlite::types::ValueRef::Text(bytes) => {
                            let s = String::from_utf8_lossy(bytes);
                            resolve_book_name(&s)
                        }
                        rusqlite::types::ValueRef::Integer(i) => {
                            BookId::new((i.saturating_sub(1)) as u8)
                        }
                        _ => None,
                    };
                    Ok((
                        book_id,
                        r.get::<_, u16>(1)?,
                        r.get::<_, u16>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                });
                if let Ok(iter) = rows {
                    for row in iter.flatten() {
                        if let Some(book) = row.0 {
                            let clean = clean_verse_text(&row.3);
                            if !clean.is_empty() {
                                verses.insert(VerseRef::new(book, row.1, row.2), clean);
                            }
                        }
                    }
                    if !verses.is_empty() {
                        break;
                    }
                }
            }
        }
    }

    if verses.is_empty() {
        return Err("SQLite database did not contain a recognized verses table.".into());
    }
    let id = stem_id(path);
    Ok(BibleTranslation {
        id: id.clone(),
        name: if name.is_empty() { id } else { name },
        copyright: "User Local Import".into(),
        bundled: false,
        verses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_scrollmapper_and_flat_json() {
        let scroll = r#"{"translation":"TPT","books":[{"name":"John","chapters":[{"chapter":3,"verses":[{"verse":16,"text":"For here is the way God loved the world."}]}]}]}"#;
        let t = import_json_str(scroll, "TPT".into()).unwrap();
        assert_eq!(t.get(VerseRef::new(BookId(42), 3, 16)), Some("For here is the way God loved the world."));

        let flat = r#"[{"book":"Psalm","chapter":23,"verse":1,"text":"The Lord is my shepherd."}]"#;
        let t2 = import_json_str(flat, "CUSTOM".into()).unwrap();
        assert_eq!(t2.get(VerseRef::new(BookId(18), 23, 1)), Some("The Lord is my shepherd."));
    }

    #[test]
    fn imports_zefania_xml() {
        let xml = r#"<XMLBIBLE biblename="Test Zefania"><BIBLEBOOK bnumber="43" bname="John"><CHAPTER cnumber="3"><VERS vnumber="16">For God so loved the world.</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#;
        let t = import_xml_str(xml, "ZEF".into()).unwrap();
        assert_eq!(t.name, "Test Zefania");
        assert_eq!(t.get(VerseRef::new(BookId(42), 3, 16)), Some("For God so loved the world."));
    }

    #[test]
    fn imports_osis_xml() {
        let xml = r#"<osis><osisText osisIDWork="TPT"><verse osisID="John.3.16">God loved the world.</verse></osisText></osis>"#;
        let t = import_xml_str(xml, "OSIS".into()).unwrap();
        assert_eq!(t.get(VerseRef::new(BookId(42), 3, 16)), Some("God loved the world."));
    }

    #[test]
    fn imports_usfm() {
        let usfm = "\\id JHN The Gospel of John\n\\c 3\n\\p\n\\v 16 For God so loved \\f + footnote \\f*the world.\n";
        let t = import_usfm_str(usfm, "USFM".into()).unwrap();
        assert_eq!(
            t.get(VerseRef::new(BookId(42), 3, 16)),
            Some("For God so loved the world.")
        );
    }

    #[test]
    fn imports_sqlite_openlp_and_flat() {
        let dir = std::env::temp_dir().join(format!("beacon_sql_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("tpt.sqlite");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE metadata (key TEXT, value TEXT);
                 INSERT INTO metadata VALUES ('name', 'The Passion Translation');
                 CREATE TABLE book (id INTEGER PRIMARY KEY, name TEXT);
                 INSERT INTO book VALUES (1, 'John');
                 CREATE TABLE verse (book_id INTEGER, chapter INTEGER, verse INTEGER, text TEXT);
                 INSERT INTO verse VALUES (1, 3, 16, 'For here is the way God loved the world.');",
            )
            .unwrap();
        }
        let t = import_bible_from_path(&db, Some("TPT"), None).unwrap();
        assert_eq!(t.id, "TPT");
        assert_eq!(t.name, "The Passion Translation");
        assert_eq!(
            t.get(VerseRef::new(BookId(42), 3, 16)),
            Some("For here is the way God loved the world.")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
