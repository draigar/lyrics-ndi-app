use serde::{Deserialize, Serialize};

/// Per-character visual text attributes for both editor, preview, and NDI output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub struct CharStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

impl CharStyle {
    pub const fn normal() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
        }
    }

    pub const fn is_normal(self) -> bool {
        !self.bold && !self.italic && !self.underline && !self.strikethrough
    }
}

/// Active state summary for the toolbar buttons over a target range (selection or all text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StyleSummary {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub normal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleFlag {
    Bold,
    Italic,
    Underline,
    Strikethrough,
}

/// Contiguous byte-range run sharing a single `CharStyle`, used for `egui::text::LayoutJob`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleRun {
    pub start_byte: usize,
    pub end_byte: usize,
    pub style: CharStyle,
}

/// Sizing strategy for NDI lower-third and preview text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SizingMode {
    /// Explicit numeric font size in frame pixels (12..=120).
    #[default]
    Custom,
    /// Dynamically fit each active card to the available frame width and lower-third height.
    AutoCard,
    /// Compute one uniform font size across the entire song so every card shares the same scale.
    UniformSong,
}

/// Tracks per-character `CharStyle` aligned 1:1 with Unicode scalar values (`char`s) in `raw_lyrics`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyledBuffer {
    styles: Vec<CharStyle>,
    default_style: CharStyle,
}

impl StyledBuffer {
    pub fn new(text: &str) -> Self {
        let len = text.chars().count();
        Self {
            styles: vec![CharStyle::normal(); len],
            default_style: CharStyle::normal(),
        }
    }

    pub fn styles(&self) -> &[CharStyle] {
        &self.styles
    }

    pub fn default_style(&self) -> CharStyle {
        self.default_style
    }

    pub fn reset(&mut self, text: &str, style: CharStyle) {
        self.default_style = style;
        self.styles = vec![style; text.chars().count()];
    }

    pub fn ensure_len(&mut self, text: &str) {
        let needed = text.chars().count();
        if self.styles.len() != needed {
            self.styles.resize(needed, self.default_style);
        }
    }

    /// Reconcile `styles` after an arbitrary edit in `TextEdit` via prefix/suffix char diffing.
    pub fn sync_after_edit(&mut self, prev_text: &str, new_text: &str) {
        if prev_text == new_text {
            self.ensure_len(new_text);
            return;
        }
        let prev_chars: Vec<char> = prev_text.chars().collect();
        let new_chars: Vec<char> = new_text.chars().collect();
        if self.styles.len() != prev_chars.len() {
            self.styles.resize(prev_chars.len(), self.default_style);
        }

        let mut prefix = 0;
        let min_len = prev_chars.len().min(new_chars.len());
        while prefix < min_len && prev_chars[prefix] == new_chars[prefix] {
            prefix += 1;
        }

        let mut suffix = 0;
        while suffix < (prev_chars.len() - prefix).min(new_chars.len() - prefix)
            && prev_chars[prev_chars.len() - 1 - suffix]
                == new_chars[new_chars.len() - 1 - suffix]
        {
            suffix += 1;
        }

        let inherit_style = if prefix > 0 {
            self.styles[prefix - 1]
        } else {
            self.default_style
        };
        let inserted = new_chars.len() - prefix - suffix;

        let mut updated = Vec::with_capacity(new_chars.len());
        updated.extend_from_slice(&self.styles[..prefix]);
        updated.resize(prefix + inserted, inherit_style);
        updated.extend_from_slice(&self.styles[prev_chars.len() - suffix..]);
        self.styles = updated;
    }

    fn normalized_range(&self, range: Option<(usize, usize)>) -> Option<(usize, usize)> {
        let (a, b) = range?;
        let lo = a.min(b).min(self.styles.len());
        let hi = a.max(b).min(self.styles.len());
        if lo < hi { Some((lo, hi)) } else { None }
    }

    /// Summarize which flags are active across the selected range (or all text if `range` is `None`).
    pub fn summary(&self, range: Option<(usize, usize)>) -> StyleSummary {
        let slice = match self.normalized_range(range) {
            Some((lo, hi)) => &self.styles[lo..hi],
            None => &self.styles[..],
        };
        if slice.is_empty() {
            let d = self.default_style;
            return StyleSummary {
                bold: d.bold,
                italic: d.italic,
                underline: d.underline,
                strikethrough: d.strikethrough,
                normal: d.is_normal(),
            };
        }
        StyleSummary {
            bold: slice.iter().all(|s| s.bold),
            italic: slice.iter().all(|s| s.italic),
            underline: slice.iter().all(|s| s.underline),
            strikethrough: slice.iter().all(|s| s.strikethrough),
            normal: slice.iter().all(|s| s.is_normal()),
        }
    }

    /// Toggle `flag` on the selected char range, or across all text when `range` is `None`/empty.
    pub fn toggle_flag(&mut self, flag: StyleFlag, range: Option<(usize, usize)>) {
        let target_val = match flag {
            StyleFlag::Bold => !self.summary(range).bold,
            StyleFlag::Italic => !self.summary(range).italic,
            StyleFlag::Underline => !self.summary(range).underline,
            StyleFlag::Strikethrough => !self.summary(range).strikethrough,
        };

        let set_flag = |s: &mut CharStyle| match flag {
            StyleFlag::Bold => s.bold = target_val,
            StyleFlag::Italic => s.italic = target_val,
            StyleFlag::Underline => s.underline = target_val,
            StyleFlag::Strikethrough => s.strikethrough = target_val,
        };

        if let Some((lo, hi)) = self.normalized_range(range) {
            for s in &mut self.styles[lo..hi] {
                set_flag(s);
            }
        } else {
            set_flag(&mut self.default_style);
            for s in &mut self.styles {
                set_flag(s);
            }
        }
    }

    /// Reset all formatting attributes to plain/normal on the selection or all text.
    pub fn normalize(&mut self, range: Option<(usize, usize)>) {
        if let Some((lo, hi)) = self.normalized_range(range) {
            for s in &mut self.styles[lo..hi] {
                *s = CharStyle::normal();
            }
        } else {
            self.default_style = CharStyle::normal();
            for s in &mut self.styles {
                *s = CharStyle::normal();
            }
        }
    }

    /// Group `text` into contiguous byte runs sharing the same `CharStyle`.
    pub fn runs(&self, text: &str) -> Vec<StyleRun> {
        if text.is_empty() {
            return Vec::new();
        }
        let mut runs = Vec::new();
        let mut iter = text.char_indices().enumerate();
        let Some((_, (first_byte, _))) = iter.next() else {
            return runs;
        };
        let mut run_start = first_byte;
        let mut run_style = self.styles.first().copied().unwrap_or(self.default_style);

        for (char_idx, (byte_idx, _ch)) in iter {
            let st = self
                .styles
                .get(char_idx)
                .copied()
                .unwrap_or(self.default_style);
            if st != run_style {
                runs.push(StyleRun {
                    start_byte: run_start,
                    end_byte: byte_idx,
                    style: run_style,
                });
                run_start = byte_idx;
                run_style = st;
            }
        }
        runs.push(StyleRun {
            start_byte: run_start,
            end_byte: text.len(),
            style: run_style,
        });
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_selection_and_all_and_normalize() {
        let text = "Amazing grace";
        let mut buf = StyledBuffer::new(text);
        assert!(buf.summary(None).normal);

        // Bold only "grace" (chars 8..13)
        buf.toggle_flag(StyleFlag::Bold, Some((8, 13)));
        assert!(buf.summary(Some((8, 13))).bold);
        assert!(!buf.summary(Some((0, 7))).bold);
        assert!(!buf.summary(None).bold);

        // Italicize all text
        buf.toggle_flag(StyleFlag::Italic, None);
        assert!(buf.summary(None).italic);
        assert!(buf.summary(Some((8, 13))).bold);

        // Normalize only "grace"
        buf.normalize(Some((8, 13)));
        assert!(buf.summary(Some((8, 13))).normal);
        assert!(buf.summary(Some((0, 7))).italic);

        // Normalize all
        buf.normalize(None);
        assert!(buf.summary(None).normal);
    }

    #[test]
    fn sync_after_edit_preserves_surrounding_styles() {
        let prev = "Hello world";
        let mut buf = StyledBuffer::new(prev);
        buf.toggle_flag(StyleFlag::Bold, Some((0, 5))); // "Hello" bold
        buf.toggle_flag(StyleFlag::Underline, Some((6, 11))); // "world" underlined

        let next = "Hello dear world";
        buf.sync_after_edit(prev, next);
        assert_eq!(buf.styles().len(), next.chars().count());
        assert!(buf.summary(Some((0, 5))).bold);
        assert!(buf.summary(Some((11, 16))).underline);
        assert!(!buf.summary(Some((11, 16))).bold);
    }

    #[test]
    fn runs_group_adjacent_identical_styles() {
        let text = "Hi there";
        let mut buf = StyledBuffer::new(text);
        buf.toggle_flag(StyleFlag::Bold, Some((0, 2)));
        let runs = buf.runs(text);
        assert_eq!(runs.len(), 2);
        assert_eq!(&text[runs[0].start_byte..runs[0].end_byte], "Hi");
        assert!(runs[0].style.bold);
        assert_eq!(&text[runs[1].start_byte..runs[1].end_byte], " there");
        assert!(!runs[1].style.bold);
    }
}
