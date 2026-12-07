//! Changing the text in place: replacements of byte ranges applied together, and the layout of
//! the lines around them (indentation, line breaks, trailing comments).

use std::ops::Range;

/// One replacement of a byte range of the text; an insertion when the range is empty.
#[derive(Debug)]
struct Splice {
    range: Range<usize>,
    text: String,
}

/// Replacements planned against one text, applied together so every range stays valid.
#[derive(Debug, Default)]
pub(super) struct Splices(Vec<Splice>);

impl Splices {
    pub(super) fn replace(&mut self, range: Range<usize>, text: impl Into<String>) {
        self.0.push(Splice {
            range,
            text: text.into(),
        });
    }

    pub(super) fn insert(&mut self, at: usize, text: impl Into<String>) {
        self.replace(at..at, text);
    }

    pub(super) fn delete(&mut self, range: Range<usize>) {
        self.replace(range, "");
    }

    /// Applies every replacement to `text`. Insertions at one offset land in the order they
    /// were planned, and overlapping deletions merge into one.
    pub(super) fn apply(self, text: &mut String) {
        let mut splices = self.0;
        let mut merged: Vec<Splice> = Vec::with_capacity(splices.len());

        splices.sort_by_key(|splice| splice.range.start);

        for splice in splices {
            match merged.last_mut() {
                Some(last)
                    if splice.range.start < last.range.end
                        && last.text.is_empty()
                        && splice.text.is_empty() =>
                {
                    last.range.end = last.range.end.max(splice.range.end);
                }
                _ => merged.push(splice),
            }
        }

        for splice in merged.into_iter().rev() {
            text.replace_range(splice.range, &splice.text);
        }
    }
}

/// The lines of a text, for placing an edit among them.
#[derive(Clone, Copy)]
pub(super) struct Layout<'a> {
    pub(super) text: &'a str,
}

impl<'a> Layout<'a> {
    /// The text's line break: `\r\n` when it uses it anywhere, else `\n`.
    pub(super) fn newline(self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// The offset where the line holding `at` starts.
    pub(super) fn line_start(self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |newline| newline + 1)
    }

    /// The leading spaces and tabs of the line holding `at`.
    pub(super) fn indent(self, at: usize) -> &'a str {
        let line = &self.text[self.line_start(at)..];
        let len = line.len() - line.trim_start_matches([' ', '\t']).len();

        &line[..len]
    }

    /// Whether only spaces and tabs come before `at` on its line.
    fn starts_line(self, at: usize) -> bool {
        self.text[self.line_start(at)..at]
            .chars()
            .all(|c| matches!(c, ' ' | '\t'))
    }

    /// `at` moved past the spaces and tabs that follow it.
    pub(super) fn skip_spaces(self, at: usize) -> usize {
        let rest = &self.text[at..];

        at + rest.len() - rest.trim_start_matches([' ', '\t']).len()
    }

    /// The offset of the line break ending the line holding `at`, or the end of the text, when
    /// only spaces, tabs and a `//` comment follow `at` on it.
    pub(super) fn line_break(self, at: usize) -> Option<usize> {
        let at = self.skip_spaces(at);
        let rest = &self.text[at..];
        let line = rest.find('\n').unwrap_or(rest.len());
        let tail = rest[..line].trim_end_matches('\r');

        (tail.is_empty() || tail.starts_with("//")).then(|| at + tail.len())
    }

    /// The whole lines holding `range`, line breaks included, when nothing else is on them but
    /// spaces, tabs and a trailing `//` comment.
    pub(super) fn whole_lines(self, range: Range<usize>) -> Option<Range<usize>> {
        if !self.starts_line(range.start) {
            return None;
        }

        let end = self.line_break(range.end)?;
        let rest = &self.text[end..];
        let after = if rest.starts_with("\r\n") {
            2
        } else {
            usize::from(rest.starts_with('\n'))
        };

        Some(self.line_start(range.start)..end + after)
    }

    /// `rendered` laid out at `indent`: every line after its first indented, with the text's
    /// line break. `ron` breaks lines with `\r\n` on Windows, so either break is read as one;
    /// a string's own line breaks are escaped, never raw.
    pub(super) fn indented(self, rendered: &str, indent: &str) -> String {
        rendered
            .replace("\r\n", "\n")
            .replace('\n', &format!("{}{indent}", self.newline()))
    }
}
