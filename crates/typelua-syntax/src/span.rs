//! Byte spans produced by the syntax layer.

/// A byte range in the original source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Inclusive byte offset.
    pub start: usize,
    /// Exclusive byte offset.
    pub end: usize,
}

impl Span {
    /// The bytes from `start` up to `end`, without `end`.
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end, "span start {start} is after end {end}");
        Self { start, end }
    }

    /// The source text this span covers.
    pub fn text(self, src: &str) -> &str {
        &src[self.start..self.end]
    }
}
