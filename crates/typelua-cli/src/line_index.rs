pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while i < bytes.len() {
            let byte = bytes[i];
            i += 1;
            if byte == b'\n' || byte == b'\r' {
                // `\r\n` and `\n\r` are one line break.
                let pair = if byte == b'\n' { b'\r' } else { b'\n' };
                if bytes.get(i) == Some(&pair) {
                    i += 1;
                }
                starts.push(i);
            }
        }
        Self { starts }
    }

    pub fn line_column(&self, source: &str, offset: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let line_start = self.starts[line];
        let column = source[line_start..offset].chars().count();
        (line + 1, column + 1)
    }

    pub fn line_text<'a>(&self, source: &'a str, line: usize) -> &'a str {
        let start = self.starts[line - 1];
        let end = self.starts.get(line).map_or(source.len(), |&next| next);
        source[start..end].trim_end_matches(['\n', '\r'])
    }
}

#[cfg(test)]
mod tests {
    use super::LineIndex;

    #[test]
    fn finds_line_and_column() {
        let source = "a\nbc\n";
        let index = LineIndex::new(source);
        assert_eq!(index.line_column(source, 0), (1, 1));
        assert_eq!(index.line_column(source, 3), (2, 2));
        assert_eq!(index.line_column(source, 5), (3, 1));
    }

    #[test]
    fn line_text_drops_the_line_break() {
        let source = "a\r\nbc";
        let index = LineIndex::new(source);
        assert_eq!(index.line_text(source, 1), "a");
        assert_eq!(index.line_text(source, 2), "bc");
    }

    #[test]
    fn counts_characters_not_bytes() {
        let source = "é = 1";
        assert_eq!(LineIndex::new(source).line_column(source, 3), (1, 3));
    }

    #[test]
    fn carriage_return_ends_a_line() {
        let source = "a\rb\r\nc\n\rd";
        let index = LineIndex::new(source);
        assert_eq!(index.line_column(source, 2), (2, 1));
        assert_eq!(index.line_column(source, 5), (3, 1));
        assert_eq!(index.line_column(source, 8), (4, 1));
        assert_eq!(index.line_text(source, 2), "b");
        assert_eq!(index.line_text(source, 3), "c");
    }
}
