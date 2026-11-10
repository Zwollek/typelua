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

/// A diagnostic with its source line.
pub fn diagnostic(path: &str, source: &str, index: &LineIndex, d: &Diagnostic) -> String {
    let (line, column) = index.line_column(source, d.span.start);
    let mut text = String::new();
    for c in index.line_text(source, line).chars() {
        let hidden = c.is_control() && c != '\t';
        text.push(if hidden { '\u{FFFD}' } else { c });
    }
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
    if let Some(help) = &d.help {
        let _ = writeln!(out, "{blank} {GUTTER}|{GUTTER:#}");
        let _ = writeln!(
            out,
            "{blank} {GUTTER}={GUTTER:#} {BOLD}help{BOLD:#}: {help}"
        );
    }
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
            concat!(
                "error: undefined variable `undefined_name`\n",
                " --> a.tlua:2:7\n",
                "  |\n",
                "2 | print(undefined_name)\n",
                "  |       ^^^^^^^^^^^^^^\n",
            )
        );
    }

    #[test]
    fn shows_the_help_line() {
        assert_eq!(
            render("local elapsed = 0\nelapsed = 0.5\n"),
            concat!(
                "error: expected `integer`, found `number`\n",
                " --> a.tlua:2:11\n",
                "  |\n",
                "2 | elapsed = 0.5\n",
                "  |           ^^^\n",
                "  |\n",
                "  = help: declare `elapsed` with a type that accepts both: `elapsed: number`\n",
            )
        );
    }

    #[test]
    fn keeps_tabs_before_the_span() {
        assert_eq!(
            render("if true then\n\tprint(y)\nend\n"),
            concat!(
                "error: undefined variable `y`\n",
                " --> a.tlua:2:8\n",
                "  |\n",
                "2 | \tprint(y)\n",
                "  | \t      ^\n",
            )
        );
    }

    #[test]
    fn counts_characters_before_the_span() {
        assert_eq!(
            render("print(\"é\", y)\n"),
            concat!(
                "error: undefined variable `y`\n",
                " --> a.tlua:1:12\n",
                "  |\n",
                "1 | print(\"é\", y)\n",
                "  |            ^\n",
            )
        );
    }

    #[test]
    fn empty_span_at_the_end_gets_one_caret() {
        assert_eq!(
            render("if x then\n"),
            concat!(
                "error: expected `end`\n",
                " --> a.tlua:2:1\n",
                "  |\n",
                "2 |\n",
                "  | ^\n",
            )
        );
    }

    #[test]
    fn hides_control_characters() {
        assert_eq!(
            render("print(\"\x1b[31m\", y)\n"),
            concat!(
                "error: undefined variable `y`\n",
                " --> a.tlua:1:16\n",
                "  |\n",
                "1 | print(\"\u{FFFD}[31m\", y)\n",
                "  |                ^\n",
            )
        );
    }
}
