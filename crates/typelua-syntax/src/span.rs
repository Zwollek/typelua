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
    /// Creates a span from `start` to `end`.
    ///
    /// # Panics
    ///
    /// In debug builds, if `start > end`.
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end, "span start {start} is after end {end}");
        Self { start, end }
    }

    /// The source text this span covers.
    ///
    /// # Panics
    ///
    /// If the span is out of bounds or does not fall on `char` boundaries.
    ///
    /// # Examples
    ///
    /// ```
    /// use typelua_syntax::Span;
    ///
    /// assert_eq!(Span::new(6, 11).text("local hello = 1"), "hello");
    /// ```
    pub fn text(self, src: &str) -> &str {
        &src[self.start..self.end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_slices_source() {
        assert_eq!(Span::new(6, 11).text("local hello = 1"), "hello");
    }

    #[test]
    fn empty_span_has_empty_text() {
        assert_eq!(Span::new(3, 3).text("abc"), "");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "span start 5 is after end 3")]
    fn new_rejects_reversed_span() {
        Span::new(5, 3);
    }
}
