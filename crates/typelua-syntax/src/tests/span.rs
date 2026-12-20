use crate::Span;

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
