pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let mut starts = vec![0];
        for (i, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                starts.push(i + 1);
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
        let end = self.starts.get(line).map_or(source.len(), |&next| next - 1);
        source[start..end].trim_end_matches('\r')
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
}
