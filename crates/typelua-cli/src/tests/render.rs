use typelua_compiler::compile;

use crate::line_index::LineIndex;
use crate::render::diagnostic;

fn render(source: &str) -> String {
    let errors = compile(source).unwrap_err();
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
