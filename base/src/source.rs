use crate::arena::{Arena, Id};
use crate::span::Span;

const TOO_LARGE: &str = "source text exceeds the u32 offset space";

/// One source text and where it sits in the offset space.
pub struct SourceFile {
    pub name: String,
    pub text: String,
    pub start: u32,
    pub origin: Option<Span>,
    line_starts: Vec<u32>,
}

impl SourceFile {
    pub fn span(&self) -> Span {
        Span::new(self.start, self.start + self.text.len() as u32)
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// The text of a 1-based line without its line ending.
    pub fn line_text(&self, line: u32) -> Option<&str> {
        let index = (line as usize).checked_sub(1)?;
        let start = *self.line_starts.get(index)? as usize;
        let end = self.line_starts.get(index + 1).map_or(self.text.len(), |&next| next as usize);
        Some(self.text[start..end].trim_end_matches(['\n', '\r']))
    }

    /// Returns 0-based `(line, utf16_col)` for a global byte offset within this file.
    pub fn utf16_position(&self, offset: u32) -> Option<(u32, u32)> {
        if offset < self.start || offset > self.span().end {
            return None;
        }
        let rel = (offset - self.start) as usize;
        let line_idx = self.line_starts.partition_point(|&start| (start as usize) <= rel).saturating_sub(1);
        let line_start = *self.line_starts.get(line_idx)? as usize;
        let mut end = rel.min(self.text.len());
        while end > line_start && !self.text.is_char_boundary(end) {
            end -= 1;
        }
        let utf16_col: u32 = self.text[line_start..end].chars().map(|ch| ch.len_utf16() as u32).sum();
        Some((line_idx as u32, utf16_col))
    }

    /// Converts 0-based `(line, utf16_col)` back to a global byte offset within this file.
    pub fn offset_from_utf16(&self, line: u32, col: u32) -> Option<u32> {
        let line_idx = line as usize;
        let start = *self.line_starts.get(line_idx)? as usize;
        let raw_end = self.line_starts.get(line_idx + 1).map_or(self.text.len(), |&next| next as usize);
        let content_end = start + self.text[start..raw_end].trim_end_matches(['\n', '\r']).len();
        let mut units = 0u32;
        for (byte_rel, ch) in self.text[start..content_end].char_indices() {
            let w = ch.len_utf16() as u32;
            if units >= col || units + w > col {
                return Some(self.start + (start + byte_rel) as u32);
            }
            units += w;
        }
        Some(self.start + content_end as u32)
    }
}

/// A position as a file with a 1-based line and column counted in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub file: Id<SourceFile>,
    pub line: u32,
    pub column: u32,
}

/// Owns every source text and maps offsets back to files, lines and columns.
#[derive(Default)]
pub struct SourceMap {
    files: Arena<SourceFile>,
    next_start: u32,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_file(&mut self, name: impl Into<String>, text: impl Into<String>) -> Id<SourceFile> {
        self.add(name.into(), text.into(), None)
    }

    /// Adds generated text; `call_site` is the span that produced it.
    pub fn add_expansion(&mut self, name: impl Into<String>, text: impl Into<String>, call_site: Span) -> Id<SourceFile> {
        self.add(name.into(), text.into(), Some(call_site))
    }

    pub fn file(&self, id: Id<SourceFile>) -> &SourceFile {
        &self.files[id]
    }

    pub fn file_at(&self, offset: u32) -> Option<Id<SourceFile>> {
        let files = self.files.as_slice();
        let index = files.partition_point(|file| file.start <= offset).checked_sub(1)?;
        (offset <= files[index].span().end).then(|| Id::from_index(index as u32))
    }

    pub fn lookup(&self, offset: u32) -> Option<Location> {
        let id = self.file_at(offset)?;
        let file = &self.files[id];
        let relative = offset - file.start;
        let line = file.line_starts.partition_point(|&start| start <= relative);
        let line_start = file.line_starts[line - 1] as usize;
        let before = &file.text.as_bytes()[line_start..relative as usize];
        // Every byte that is not a UTF-8 continuation byte starts a character.
        let column = before.iter().filter(|&&byte| (byte & 0xC0) != 0x80).count() as u32 + 1;
        Some(Location { file: id, line: line as u32, column })
    }

    pub fn utf16_location(&self, offset: u32) -> Option<(Id<SourceFile>, u32, u32)> {
        let id = self.file_at(offset)?;
        let (line, col) = self.files[id].utf16_position(offset)?;
        Some((id, line, col))
    }

    pub fn utf16_range(&self, span: Span) -> Option<(Id<SourceFile>, u32, u32, u32, u32)> {
        let id = self.file_at(span.start)?;
        let file = &self.files[id];
        let (sl, sc) = file.utf16_position(span.start)?;
        let (el, ec) = file.utf16_position(span.end.min(file.span().end))?;
        Some((id, sl, sc, el, ec))
    }

    /// The text a span covers, if it lies inside one file.
    pub fn snippet(&self, span: Span) -> Option<&str> {
        let file = &self.files[self.file_at(span.start)?];
        if span.end > file.span().end {
            return None;
        }
        file.text.get((span.start - file.start) as usize..(span.end - file.start) as usize)
    }

    fn add(&mut self, name: String, text: String, origin: Option<Span>) -> Id<SourceFile> {
        let start = self.next_start;
        let len = u32::try_from(text.len()).expect(TOO_LARGE);
        let end = start.checked_add(len).expect(TOO_LARGE);
        self.next_start = end.checked_add(1).expect(TOO_LARGE);
        let newlines = text.bytes().enumerate().filter(|&(_, byte)| byte == b'\n').map(|(index, _)| index as u32 + 1);
        let line_starts = std::iter::once(0).chain(newlines).collect();
        self.files.alloc(SourceFile { name, text, start, origin, line_starts })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_consecutive_ranges() {
        let mut map = SourceMap::new();
        let a = map.add_file("a", "ab");
        let b = map.add_file("b", "cde");
        assert_eq!(map.file(a).span(), Span::new(0, 2));
        assert_eq!(map.file(b).span(), Span::new(3, 6));
    }

    #[test]
    fn file_at_finds_the_owner_including_the_end_offset() {
        let mut map = SourceMap::new();
        let a = map.add_file("a", "ab");
        let b = map.add_file("b", "cde");
        assert_eq!(map.file_at(0), Some(a));
        assert_eq!(map.file_at(2), Some(a));
        assert_eq!(map.file_at(3), Some(b));
        assert_eq!(map.file_at(6), Some(b));
        assert_eq!(map.file_at(7), None);
    }

    #[test]
    fn an_empty_file_still_owns_its_offset() {
        let mut map = SourceMap::new();
        let empty = map.add_file("empty", "");
        let next = map.add_file("next", "x");
        assert_eq!(map.file_at(0), Some(empty));
        assert_eq!(map.file_at(1), Some(next));
    }

    #[test]
    fn lookup_gives_line_and_column() {
        let mut map = SourceMap::new();
        let id = map.add_file("a", "one\ntwo\nthree");
        assert_eq!(map.lookup(0), Some(Location { file: id, line: 1, column: 1 }));
        assert_eq!(map.lookup(3), Some(Location { file: id, line: 1, column: 4 }));
        assert_eq!(map.lookup(4), Some(Location { file: id, line: 2, column: 1 }));
        assert_eq!(map.lookup(10), Some(Location { file: id, line: 3, column: 3 }));
    }

    #[test]
    fn lookup_is_relative_to_the_file() {
        let mut map = SourceMap::new();
        map.add_file("a", "x\ny\n");
        let b = map.add_file("b", "p\nq");
        let start = map.file(b).start;
        assert_eq!(map.lookup(start + 2), Some(Location { file: b, line: 2, column: 1 }));
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        let mut map = SourceMap::new();
        let id = map.add_file("a", "é=1");
        assert_eq!(map.lookup(2), Some(Location { file: id, line: 1, column: 2 }));
    }

    #[test]
    fn line_text_drops_line_endings() {
        let mut map = SourceMap::new();
        let id = map.add_file("a", "one\r\ntwo\n");
        let file = map.file(id);
        assert_eq!(file.line_text(1), Some("one"));
        assert_eq!(file.line_text(2), Some("two"));
        assert_eq!(file.line_text(3), Some(""));
        assert_eq!(file.line_text(4), None);
        assert_eq!(file.line_text(0), None);
        assert_eq!(file.line_count(), 3);
    }

    #[test]
    fn snippet_returns_the_covered_text() {
        let mut map = SourceMap::new();
        map.add_file("a", "let x");
        map.add_file("b", "fn y");
        assert_eq!(map.snippet(Span::new(4, 5)), Some("x"));
        assert_eq!(map.snippet(Span::new(6, 8)), Some("fn"));
        assert_eq!(map.snippet(Span::new(4, 8)), None);
    }

    #[test]
    fn an_expansion_records_its_call_site() {
        let mut map = SourceMap::new();
        map.add_file("main", "@derive");
        let call_site = Span::new(0, 7);
        let id = map.add_expansion("<derive>", "fn f() {}", call_site);
        assert_eq!(map.file(id).origin, Some(call_site));
    }

    #[test]
    fn utf16_positions_roundtrip_ascii_utf8_and_surrogate_pairs() {
        let mut map = SourceMap::new();
        // "😀" is 4 UTF-8 bytes and 2 UTF-16 code units; "é" is 2 UTF-8 bytes and 1 UTF-16 unit.
        let id = map.add_file("u.mote", "aé😀b\nnext");
        let file = map.file(id);
        assert_eq!(file.utf16_position(0), Some((0, 0)));
        assert_eq!(file.utf16_position(1), Some((0, 1)));
        assert_eq!(file.utf16_position(3), Some((0, 2)));
        assert_eq!(file.utf16_position(7), Some((0, 4)));
        assert_eq!(file.utf16_position(8), Some((0, 5)));
        assert_eq!(map.utf16_location(9), Some((id, 1, 0)));
        assert_eq!(file.offset_from_utf16(0, 0), Some(0));
        assert_eq!(file.offset_from_utf16(0, 1), Some(1));
        assert_eq!(file.offset_from_utf16(0, 2), Some(3));
        assert_eq!(file.offset_from_utf16(0, 4), Some(7));
        assert_eq!(file.offset_from_utf16(0, 99), Some(8));
        assert_eq!(file.offset_from_utf16(1, 2), Some(11));
        assert_eq!(map.utf16_range(Span::new(3, 8)), Some((id, 0, 2, 0, 5)));
    }
}
