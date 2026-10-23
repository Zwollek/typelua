use super::{Lexer, LexerError, LexerErrorKind, lex};
use crate::{Span, Token, TokenKind};

fn lex_tokens(source: &str) -> Vec<Token> {
    let result = lex(source);
    assert!(
        result.errors.is_empty(),
        "unexpected errors for {source:?}: {:?}",
        result.errors
    );
    result.tokens
}

fn lex_kinds(source: &str) -> Vec<TokenKind> {
    lex_tokens(source)
        .into_iter()
        .map(|token| token.kind)
        .collect()
}

fn lex_errors(source: &str) -> Vec<LexerError> {
    lex(source).errors
}

/// Exactly one error, of this kind.
fn assert_error_kind(source: &str, expected: LexerErrorKind) {
    let kinds: Vec<_> = lex_errors(source).iter().map(|error| error.kind).collect();
    assert_eq!(kinds, vec![expected], "source: {source:?}");
}

/// Exactly one error, with this kind and span.
fn assert_error(source: &str, expected: LexerErrorKind, span: Span) {
    assert_eq!(
        lex_errors(source),
        vec![LexerError::new(expected, span)],
        "source: {source:?}"
    );
}

#[test]
fn public_lex_returns_tokens_with_spans() {
    assert_eq!(
        lex_tokens("local x = 1"),
        vec![
            Token::new(TokenKind::Local, Span::new(0, 5)),
            Token::new(TokenKind::Identifier, Span::new(6, 7)),
            Token::new(TokenKind::Equal, Span::new(8, 9)),
            Token::new(TokenKind::Integer, Span::new(10, 11)),
            Token::new(TokenKind::Eof, Span::new(11, 11)),
        ]
    );
}

#[test]
fn lexes_operator_maximal_munch_edges() {
    assert_eq!(
        lex_kinds("... .. . >> >= > << <= < == = // / -> -"),
        vec![
            TokenKind::DotDotDot,
            TokenKind::DotDot,
            TokenKind::Dot,
            TokenKind::ShiftRight,
            TokenKind::GreaterEqual,
            TokenKind::Greater,
            TokenKind::ShiftLeft,
            TokenKind::LessEqual,
            TokenKind::Less,
            TokenKind::EqualEqual,
            TokenKind::Equal,
            TokenKind::FloorDiv,
            TokenKind::Slash,
            TokenKind::Arrow,
            TokenKind::Minus,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_decimal_numbers() {
    assert_eq!(
        lex_kinds("123 123. 123.456 .456 1e10 1e+10 1e-10 1.5e-2"),
        vec![
            TokenKind::Integer,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_hexadecimal_numbers() {
    assert_eq!(
        lex_kinds("0xff 0XFF 0x1.8 0x.8p1 0x1p4 0x1.8p1 0x1.8P+1 0x1p-2"),
        vec![
            TokenKind::Integer,
            TokenKind::Integer,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Float,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn dot_starts_number_only_when_followed_by_digit() {
    assert_eq!(
        lex_kinds(".5 . .. ..."),
        vec![
            TokenKind::Float,
            TokenKind::Dot,
            TokenKind::DotDot,
            TokenKind::DotDotDot,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn rejects_repeated_dots_in_number() {
    assert_error("1..2", LexerErrorKind::InvalidNumber, Span::new(0, 4));
}

#[test]
fn lexes_hexadecimal_number_with_trailing_dot() {
    assert_eq!(lex_kinds("0x1."), vec![TokenKind::Float, TokenKind::Eof]);
}

#[test]
fn hex_e_is_a_digit_not_an_exponent() {
    assert_eq!(
        lex_kinds("0x1e 0xE 0x1E2"),
        vec![
            TokenKind::Integer,
            TokenKind::Integer,
            TokenKind::Integer,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_short_strings() {
    assert_eq!(
        lex_kinds(r#""abc" 'abc' "" ''"#),
        vec![
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_named_string_escapes() {
    assert_eq!(
        lex_kinds(r#""\a" "\b" "\f" "\n" "\r" "\t" "\v" "\\" "\"" '\''"#),
        vec![
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_decimal_hex_and_unicode_escapes() {
    assert_eq!(
        lex_kinds(r"'\0' '\123' '\255' '\x41' '\u{1F600}'"),
        vec![
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_unicode_escape_boundaries() {
    assert_eq!(
        lex_kinds(r"'\u{0}' '\u{10FFFF}' '\u{D800}' '\u{110000}' '\u{7FFFFFFF}'"),
        vec![
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_hex_escape_boundaries() {
    assert_eq!(
        lex_kinds(r"'\x00' '\xFF'"),
        vec![TokenKind::String, TokenKind::String, TokenKind::Eof]
    );
}

#[test]
fn z_escape_skips_following_whitespace() {
    assert_eq!(
        lex_tokens("\"a\\z  \n\t b\"")[..],
        [
            Token::new(TokenKind::String, Span::new(0, 11)),
            Token::new(TokenKind::Eof, Span::new(11, 11)),
        ]
    );
}

#[test]
fn lexes_newline_escapes_in_short_strings() {
    assert_eq!(
        lex_kinds("\"a\\\nb\" \"a\\\r\nb\" \"a\\\n\rb\""),
        vec![
            TokenKind::String,
            TokenKind::String,
            TokenKind::String,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_lua_keywords() {
    assert_eq!(
        lex_kinds(
            "and break do else elseif end false for function goto if in local nil not or repeat return then true until while",
        ),
        vec![
            TokenKind::And,
            TokenKind::Break,
            TokenKind::Do,
            TokenKind::Else,
            TokenKind::ElseIf,
            TokenKind::End,
            TokenKind::False,
            TokenKind::For,
            TokenKind::Function,
            TokenKind::Goto,
            TokenKind::If,
            TokenKind::In,
            TokenKind::Local,
            TokenKind::Nil,
            TokenKind::Not,
            TokenKind::Or,
            TokenKind::Repeat,
            TokenKind::Return,
            TokenKind::Then,
            TokenKind::True,
            TokenKind::Until,
            TokenKind::While,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_identifiers() {
    assert_eq!(
        lex_kinds("foo _bar x123 local_name"),
        vec![
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn keywords_must_match_the_whole_identifier() {
    assert_eq!(
        lex_kinds("and andy local local_name"),
        vec![
            TokenKind::And,
            TokenKind::Identifier,
            TokenKind::Local,
            TokenKind::Identifier,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn emits_eof_once_then_returns_none() {
    let mut lexer = Lexer::new("");

    assert_eq!(
        lexer.next_token(),
        Some(Token::new(TokenKind::Eof, Span::new(0, 0)))
    );
    assert_eq!(lexer.next_token(), None);
}

#[test]
fn skips_lua_whitespace() {
    assert_eq!(
        lex_kinds(" \n\r\t\x0C\x0B+"),
        vec![TokenKind::Plus, TokenKind::Eof]
    );
}

#[test]
fn skips_line_comments() {
    assert_eq!(
        lex_kinds("-- comment\n+ -- trailing comment"),
        vec![TokenKind::Plus, TokenKind::Eof]
    );
}

#[test]
fn skips_line_comments_ending_with_crlf() {
    assert_eq!(
        lex_kinds("-- comment\r\n+"),
        vec![TokenKind::Plus, TokenKind::Eof]
    );
}

#[test]
fn skips_long_comments() {
    assert_eq!(
        lex_kinds("--[[ plain ]] + --[=[ nested ]=] -"),
        vec![TokenKind::Plus, TokenKind::Minus, TokenKind::Eof]
    );
}

#[test]
fn long_comment_close_must_use_matching_equals_count() {
    assert_eq!(
        lex_kinds("--[=[ not closed by ]] ]=]\n+"),
        vec![TokenKind::Plus, TokenKind::Eof]
    );
}

#[test]
fn lexes_long_strings() {
    assert_eq!(
        lex_kinds("[[plain]] [=[with ] inside]=]"),
        vec![TokenKind::String, TokenKind::String, TokenKind::Eof]
    );
}

#[test]
fn long_string_close_must_use_matching_equals_count() {
    let tokens = lex_tokens("[=[not closed by ]] but by ]=]");

    assert_eq!(tokens[0].kind, TokenKind::String);
    assert_eq!(tokens[1].kind, TokenKind::Eof);
}

#[test]
fn token_spans_are_byte_offsets_after_whitespace_and_comments() {
    assert_eq!(
        lex_tokens(" \t-- skip\n  +  ::")[..],
        [
            Token::new(TokenKind::Plus, Span::new(12, 13)),
            Token::new(TokenKind::DoubleColon, Span::new(15, 17)),
            Token::new(TokenKind::Eof, Span::new(17, 17)),
        ]
    );
}

#[test]
fn incomplete_long_bracket_openers_stay_separate_tokens() {
    assert_eq!(
        lex_tokens("[= [==")[..],
        [
            Token::new(TokenKind::LeftBracket, Span::new(0, 1)),
            Token::new(TokenKind::Equal, Span::new(1, 2)),
            Token::new(TokenKind::LeftBracket, Span::new(3, 4)),
            Token::new(TokenKind::EqualEqual, Span::new(4, 6)),
            Token::new(TokenKind::Eof, Span::new(6, 6)),
        ]
    );
}

#[test]
fn reports_invalid_decimal_exponent() {
    for source in ["1e", "1e+"] {
        assert_error_kind(source, LexerErrorKind::InvalidNumber);
    }
}

#[test]
fn reports_invalid_hexadecimal_number() {
    for source in ["0x", "0x1g", "0x1p+"] {
        assert_error_kind(source, LexerErrorKind::InvalidNumber);
    }
}

#[test]
fn rejects_number_followed_by_identifier_text() {
    for source in ["123abc", "123_abc"] {
        assert_error(
            source,
            LexerErrorKind::InvalidNumber,
            Span::new(0, source.len()),
        );
    }
}

#[test]
fn invalid_number_span_covers_the_whole_candidate() {
    for source in ["1.2.3", "0x1.2.3", "1e2e3"] {
        assert_error(
            source,
            LexerErrorKind::InvalidNumber,
            Span::new(0, source.len()),
        );
    }
}

#[test]
fn reports_unterminated_short_string() {
    for source in ["\"abc", "'abc\n", "\"abc\r\n"] {
        assert_error_kind(source, LexerErrorKind::UnterminatedString);
    }
}

#[test]
fn reports_invalid_escape_sequence() {
    for source in [r"'\q'", r"'\xG0'", r"'\256'"] {
        assert_error_kind(source, LexerErrorKind::InvalidEscapeSequence);
    }
}

#[test]
fn reports_invalid_unicode_escape() {
    for source in [
        r"'\u{}'",
        r"'\u{XYZ}'",
        r"'\u{80000000}'",
        r"'\u{FFFFFFFFFF}'",
    ] {
        assert_error_kind(source, LexerErrorKind::InvalidUnicodeEscape);
    }
}

#[test]
fn reports_unterminated_unicode_escape() {
    for source in [r#""\u{48""#, r#""\u{48 x""#] {
        assert_error_kind(source, LexerErrorKind::UnterminatedUnicodeEscape);
    }
}

#[test]
fn unfinished_escape_at_line_end_reports_only_the_string() {
    for source in ["\"\\u{123", "\"\\u{123\n", "\"\\", "\"\\x4\n"] {
        assert_error_kind(source, LexerErrorKind::UnterminatedString);
    }
}

#[test]
fn reports_unterminated_long_string() {
    assert_error(
        "[[abc",
        LexerErrorKind::UnterminatedLongString,
        Span::new(0, 5),
    );
}

#[test]
fn reports_unterminated_long_comment() {
    assert_error(
        "--[[abc",
        LexerErrorKind::UnterminatedLongComment,
        Span::new(0, 7),
    );
}

#[test]
fn skips_shebang_at_start_of_source() {
    assert_eq!(
        lex_kinds("#!/usr/bin/env typelua\nlocal x = 1"),
        vec![
            TokenKind::Local,
            TokenKind::Identifier,
            TokenKind::Equal,
            TokenKind::Integer,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn skips_any_first_line_starting_with_hash() {
    assert_eq!(
        lex_kinds("# comment\nlocal"),
        vec![TokenKind::Local, TokenKind::Eof]
    );
}

#[test]
fn hash_is_an_operator_after_the_first_line() {
    assert_eq!(
        lex_kinds("x\n#t"),
        vec![
            TokenKind::Identifier,
            TokenKind::Hash,
            TokenKind::Identifier,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn skips_byte_order_mark() {
    assert_eq!(
        lex_tokens("\u{FEFF}local"),
        vec![
            Token::new(TokenKind::Local, Span::new(3, 8)),
            Token::new(TokenKind::Eof, Span::new(8, 8)),
        ]
    );
}

#[test]
fn skips_shebang_after_byte_order_mark() {
    assert_eq!(
        lex_kinds("\u{FEFF}#!/usr/bin/env lua\nlocal"),
        vec![TokenKind::Local, TokenKind::Eof]
    );
}

#[test]
fn byte_order_mark_is_only_skipped_at_the_start() {
    assert_eq!(
        lex_errors("x\u{FEFF}"),
        vec![LexerError::new(
            LexerErrorKind::UnexpectedCharacter,
            Span::new(1, 4)
        )]
    );
}

// Recovery

#[test]
fn bad_escape_keeps_the_string_token() {
    let source = r#""\999 abc" x"#;
    let result = lex(source);

    assert_eq!(
        result.tokens,
        vec![
            Token::new(TokenKind::String, Span::new(0, 10)),
            Token::new(TokenKind::Identifier, Span::new(11, 12)),
            Token::new(TokenKind::Eof, Span::new(12, 12)),
        ]
    );
    assert_eq!(
        result.errors,
        vec![LexerError::new(
            LexerErrorKind::InvalidEscapeSequence,
            Span::new(1, 5),
        )]
    );
}

#[test]
fn unterminated_string_does_not_affect_the_next_line() {
    let result = lex("\"abc\nlocal x");
    let kinds: Vec<_> = result.tokens.iter().map(|token| token.kind).collect();

    assert_eq!(
        kinds,
        vec![
            TokenKind::Error,
            TokenKind::Local,
            TokenKind::Identifier,
            TokenKind::Eof,
        ]
    );
    assert_eq!(
        result.errors,
        vec![LexerError::new(
            LexerErrorKind::UnterminatedString,
            Span::new(0, 4),
        )]
    );
}

#[test]
fn each_unexpected_character_is_its_own_error() {
    let result = lex("@@ x");

    assert_eq!(
        result.tokens,
        vec![
            Token::new(TokenKind::Error, Span::new(0, 1)),
            Token::new(TokenKind::Error, Span::new(1, 2)),
            Token::new(TokenKind::Identifier, Span::new(3, 4)),
            Token::new(TokenKind::Eof, Span::new(4, 4)),
        ]
    );
    assert_eq!(
        result.errors,
        vec![
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(0, 1)),
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(1, 2)),
        ]
    );
}

#[test]
fn non_ascii_character_is_one_error() {
    assert_eq!(
        lex_errors("a é “b”"),
        vec![
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(2, 4)),
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(5, 8)),
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(9, 12)),
        ]
    );
}

#[test]
fn separate_unexpected_characters_are_separate_errors() {
    assert_eq!(
        lex_errors("@ x $"),
        vec![
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(0, 1)),
            LexerError::new(LexerErrorKind::UnexpectedCharacter, Span::new(4, 5)),
        ]
    );
}

#[test]
fn eof_is_always_the_last_token() {
    for source in ["", "x", "\"abc", "[[abc", "--[[abc", "1..", "@", "'\\q'"] {
        let tokens = lex(source).tokens;
        let eof_count = tokens
            .iter()
            .filter(|token| token.kind == TokenKind::Eof)
            .count();

        assert_eq!(eof_count, 1, "source: {source:?}");
        assert_eq!(
            tokens.last().map(|token| token.kind),
            Some(TokenKind::Eof),
            "source: {source:?}"
        );
    }
}

#[test]
fn accepts_any_bytes_in_strings_and_comments() {
    // Like Lua: `strings.lua` from the Lua 5.4 test suite has raw Latin-1 bytes.
    assert_eq!(lex(b"local s = 't\xe9s' -- caf\xe9\n").errors, vec![]);
}

#[test]
fn invalid_byte_outside_strings_is_an_error() {
    assert_eq!(
        lex(b"a \xff b").errors,
        vec![LexerError::new(
            LexerErrorKind::UnexpectedCharacter,
            Span::new(2, 3)
        )]
    );
}

#[test]
fn spans_never_split_a_character() {
    let templates = [
        "#", "\"\\#\"", "'\\x#'", "'\\u{#}'", "1#", "\"#", "[[#", "--[[#",
    ];
    for character in ["ń", "→", "😀"] {
        for template in templates {
            let source = template.replace('#', character);
            let result = lex(&source);
            let token_spans = result.tokens.iter().map(|token| token.span);
            let error_spans = result.errors.iter().map(|error| error.span);
            for span in token_spans.chain(error_spans) {
                assert!(
                    source.is_char_boundary(span.start) && source.is_char_boundary(span.end),
                    "{source:?}: {span:?}"
                );
            }
        }
    }
}
