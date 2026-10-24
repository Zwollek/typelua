use std::fmt::Write;

use anstyle::{AnsiColor, Style};
use typelua_compiler::Diagnostic;

use crate::line_index::LineIndex;

const ERROR: Style = AnsiColor::Red.on_default().bold();
const GUTTER: Style = AnsiColor::Blue.on_default().bold();
const BOLD: Style = Style::new().bold();

/// One `error: ...` line.
pub fn error(message: &str) -> String {
    format!("{ERROR}error{ERROR:#}{BOLD}: {message}{BOLD:#}")
}

/// A diagnostic with its source line, like rustc.
pub fn diagnostic(path: &str, source: &str, index: &LineIndex, d: &Diagnostic) -> String {
    let (line, column) = index.line_column(source, d.span.start);
    let text = index.line_text(source, line);
    let number = line.to_string();
    let blank = " ".repeat(number.len());

    // Keep tabs from the line, so `^` lines up in any tab width.
    let pad: String = text
        .chars()
        .take(column - 1)
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect();

    // An empty span, like a missing `end`, still gets one `^`.
    let width = source[d.span.start..d.span.end]
        .chars()
        .take_while(|&c| !matches!(c, '\n' | '\r'))
        .count()
        .max(1);
    let carets = "^".repeat(width);

    let mut out = error(&d.message);
    out.push('\n');
    let _ = writeln!(out, "{blank}{GUTTER}-->{GUTTER:#} {path}:{line}:{column}");
    let _ = writeln!(out, "{blank} {GUTTER}|{GUTTER:#}");
    let _ = write!(out, "{GUTTER}{number} |{GUTTER:#}");
    if !text.is_empty() {
        let _ = write!(out, " {text}");
    }
    out.push('\n');
    let _ = writeln!(
        out,
        "{blank} {GUTTER}|{GUTTER:#} {pad}{ERROR}{carets}{ERROR:#}"
    );
    out
}

#[cfg(test)]
mod tests {
    use typelua_compiler::{Diagnostic, compile};

    use super::diagnostic;
    use crate::line_index::LineIndex;

    fn render(source: &str) -> String {
        let errors: Vec<Diagnostic> = compile(source).unwrap_err();
        let index = LineIndex::new(source);
        let out = diagnostic("a.tlua", source, &index, &errors[0]);
        anstream::adapter::strip_str(&out).to_string()
    }

    #[test]
    fn underlines_the_span() {
        assert_eq!(
            render("local x = 1\nprint(undefined_name)\n"),
            "\
error: undefined variable `undefined_name`
 --> a.tlua:2:7
  |
2 | print(undefined_name)
  |       ^^^^^^^^^^^^^^
"
        );
    }

    #[test]
    fn keeps_tabs_before_the_span() {
        assert_eq!(
            render("if true then\n\tprint(y)\nend\n"),
            "\
error: undefined variable `y`
 --> a.tlua:2:8
  |
2 | \tprint(y)
  | \t      ^
"
        );
    }

    #[test]
    fn counts_characters_before_the_span() {
        assert_eq!(
            render("print(\"é\", y)\n"),
            "\
error: undefined variable `y`
 --> a.tlua:1:12
  |
1 | print(\"é\", y)
  |            ^
"
        );
    }

    #[test]
    fn empty_span_at_the_end_gets_one_caret() {
        assert_eq!(
            render("if x then\n"),
            "\
error: expected `end`
 --> a.tlua:2:1
  |
2 |
  | ^
"
        );
    }
}
