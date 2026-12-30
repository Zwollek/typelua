//! Lines and columns of byte offsets.

/// The byte offset where each line of a source starts.
pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    /// Finds the lines of `source`; `\n`, `\r` and both together end a line.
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

    /// The line and the column of a byte offset, both from 1; the column counts characters.
    pub fn line_column(&self, source: &str, offset: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let line_start = self.starts[line];
        let column = source[line_start..offset].chars().count();
        (line + 1, column + 1)
    }

    /// The text of a line, counted from 1, without its line break.
    pub fn line_text<'a>(&self, source: &'a str, line: usize) -> &'a str {
        let start = self.starts[line - 1];
        let end = self.starts.get(line).map_or(source.len(), |&next| next);
        source[start..end].trim_end_matches(['\n', '\r'])
    }
}
