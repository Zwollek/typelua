//! Diagnostics as text for the terminal.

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
