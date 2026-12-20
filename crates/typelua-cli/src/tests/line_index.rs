use crate::line_index::LineIndex;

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
