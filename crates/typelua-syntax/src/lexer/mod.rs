//! Lexer for Typelua.

mod error;

pub use error::{LexerError, LexerErrorKind};

use crate::{Span, Token, TokenKind};

/// A streaming lexer: yields tokens one by one, ending with `TokenKind::Eof`.
pub struct Lexer<'source> {
    source: &'source [u8],
    position: usize,
    emitted_eof: bool,
    errors: Vec<LexerError>,
}

/// The result of lexing a whole source.
#[derive(Debug)]
pub struct LexResult {
    pub tokens: Vec<Token>,
    pub errors: Vec<LexerError>,
}

fn is_lua_whitespace(ch: u8) -> bool {
    // Lua whitespace includes form feed and vertical tab.
    matches!(ch, b' ' | b'\n' | b'\r' | b'\t' | b'\x0C' | b'\x0B')
}

impl<'source> Lexer<'source> {
    // Cursor
    /// A lexer at the start of `source`, after a byte order mark.
    pub fn new<S: AsRef<[u8]> + ?Sized>(source: &'source S) -> Self {
        let mut lexer = Self {
            source: source.as_ref(),
            position: 0,
            emitted_eof: false,
            errors: Vec::new(),
        };

        // Skip BOM
        if lexer.source.starts_with(b"\xEF\xBB\xBF") {
            lexer.position = 3;
        }

        lexer.skip_shebang();
        lexer
    }

    fn is_eof(&self) -> bool {
        self.position >= self.source.len()
    }

    fn current(&self) -> Option<u8> {
        self.source.get(self.position).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let ch = self.current()?;
        self.position += 1;
        Some(ch)
    }

    fn advance_if(&mut self, expected: u8) -> bool {
        if self.current() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    // Finishes a UTF-8 character.
    fn skip_continuation_bytes(&mut self) {
        while matches!(self.current(), Some(0x80..=0xBF)) {
            self.advance();
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.source.get(self.position + offset).copied()
    }

    fn at_line_end(&self) -> bool {
        matches!(self.current(), None | Some(b'\n' | b'\r'))
    }

    // Spans and tokens
    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.position)
    }

    fn token_from(&self, kind: TokenKind, start: usize) -> Token {
        Token::new(kind, self.span_from(start))
    }

    // Whitespace and comments
    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.current() {
            if is_lua_whitespace(ch) {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn skip_line_comment(&mut self) {
        while let Some(ch) = self.current() {
            self.advance();

            if ch == b'\n' || ch == b'\r' {
                break;
            }
        }
    }

    fn skip_long_comment(&mut self, start: usize, eq_count: usize) {
        if !self.consume_long_bracket(eq_count) {
            self.error(LexerErrorKind::UnterminatedLongComment, start);
        }
    }

    fn skip_shebang(&mut self) {
        // Like Lua: a first line starting with `#` is skipped, not only `#!`.
        if self.current() == Some(b'#') {
            self.skip_line_comment();
        }
    }

    // Long brackets

    // Lua long brackets use the same number of `=` on both sides
    fn long_bracket_level(&self) -> Option<usize> {
        if self.current() != Some(b'[') {
            return None;
        }

        let mut offset = 1;
        let mut eq_count = 0;

        while self.peek(offset) == Some(b'=') {
            eq_count += 1;
            offset += 1;
        }

        if self.peek(offset) == Some(b'[') {
            Some(eq_count)
        } else {
            None
        }
    }

    fn skip_trivia(&mut self) {
        loop {
            self.skip_whitespace();

            if self.current() != Some(b'-') || self.peek(1) != Some(b'-') {
                break;
            }

            let comment_start = self.position;

            self.advance();
            self.advance();

            if let Some(eq_count) = self.long_bracket_level() {
                self.skip_long_comment(comment_start, eq_count);
            } else {
                self.skip_line_comment();
            }
        }
    }

    // Long bracket closing
    fn matches_long_close(&self, eq_count: usize) -> bool {
        if self.current() != Some(b']') {
            return false;
        }

        let mut offset = 1;

        for _ in 0..eq_count {
            if self.peek(offset) != Some(b'=') {
                return false;
            }

            offset += 1;
        }

        self.peek(offset) == Some(b']')
    }

    fn advance_long_close(&mut self, eq_count: usize) {
        self.advance(); // closing ]

        for _ in 0..eq_count {
            self.advance();
        }

        self.advance(); // final ]
    }

    /// Skips `[==[ ... ]==]`. Returns `false` if the source ends first.
    fn consume_long_bracket(&mut self, eq_count: usize) -> bool {
        self.advance(); // opening [
        for _ in 0..eq_count {
            self.advance(); // =
        }
        self.advance(); // second [

        while !self.is_eof() {
            if self.matches_long_close(eq_count) {
                self.advance_long_close(eq_count);
                return true;
            }
            self.advance();
        }

        false
    }

    // Left brackets and long strings
    fn lex_left_bracket(&mut self) -> Token {
        let start = self.position;
        let Some(eq_count) = self.long_bracket_level() else {
            self.advance();
            return self.token_from(TokenKind::LeftBracket, start);
        };

        self.lex_long_string(start, eq_count)
    }

    fn lex_long_string(&mut self, start: usize, eq_count: usize) -> Token {
        if self.consume_long_bracket(eq_count) {
            self.token_from(TokenKind::String, start)
        } else {
            self.error(LexerErrorKind::UnterminatedLongString, start);
            self.token_from(TokenKind::Error, start)
        }
    }

    // Numbers
    fn lex_number(&mut self) -> Token {
        let start = self.position;
        let is_hex = self.current() == Some(b'0') && matches!(self.peek(1), Some(b'x' | b'X'));
        let exponent_markers = if is_hex { b"pP" } else { b"eE" };
        let mut previous = None;

        while let Some(ch) = self.current() {
            let follows_exponent =
                previous.is_some_and(|previous| exponent_markers.contains(&previous));

            if ch.is_ascii_alphanumeric()
                || ch == b'_'
                || ch == b'.'
                || (matches!(ch, b'+' | b'-') && follows_exponent)
            {
                previous = self.advance();
            } else {
                break;
            }
        }

        let candidate = &self.source[start..self.position];
        let valid = if is_hex {
            Self::is_valid_hex_numeral(candidate)
        } else {
            Self::is_valid_decimal_numeral(candidate)
        };

        if !valid {
            self.error(LexerErrorKind::InvalidNumber, start);
            return self.token_from(TokenKind::Error, start);
        }

        let markers: &[u8] = if is_hex { b".pP" } else { b".eE" };
        let is_float = candidate.iter().any(|byte| markers.contains(byte));

        let kind = if is_float {
            TokenKind::Float
        } else {
            TokenKind::Integer
        };

        self.token_from(kind, start)
    }

    fn is_valid_decimal_numeral(candidate: &[u8]) -> bool {
        let bytes = candidate;
        let mut position = 0;
        let integer_digits = Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_digit);

        let fractional_digits = if bytes.get(position) == Some(&b'.') {
            position += 1;
            Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_digit)
        } else {
            0
        };

        if integer_digits == 0 && fractional_digits == 0 {
            return false;
        }

        if matches!(bytes.get(position), Some(b'e' | b'E')) {
            position += 1;
            if matches!(bytes.get(position), Some(b'+' | b'-')) {
                position += 1;
            }
            if Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_digit) == 0 {
                return false;
            }
        }

        position == bytes.len()
    }

    fn is_valid_hex_numeral(candidate: &[u8]) -> bool {
        let bytes = candidate;
        let mut position = 2; // 0x or 0X
        let integer_digits =
            Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_hexdigit);

        let fractional_digits = if bytes.get(position) == Some(&b'.') {
            position += 1;
            Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_hexdigit)
        } else {
            0
        };

        if integer_digits == 0 && fractional_digits == 0 {
            return false;
        }

        if matches!(bytes.get(position), Some(b'p' | b'P')) {
            position += 1;
            if matches!(bytes.get(position), Some(b'+' | b'-')) {
                position += 1;
            }
            if Self::consume_ascii_digits(bytes, &mut position, u8::is_ascii_digit) == 0 {
                return false;
            }
        }

        position == bytes.len()
    }

    fn consume_ascii_digits(
        bytes: &[u8],
        position: &mut usize,
        predicate: fn(&u8) -> bool,
    ) -> usize {
        let start = *position;
        while bytes.get(*position).is_some_and(predicate) {
            *position += 1;
        }
        *position - start
    }

    // Operators and punctuation
    fn lex_symbol(&mut self, ch: u8) -> Token {
        let start = self.position;

        if ch == b'[' {
            return self.lex_left_bracket();
        }

        self.advance();

        let kind = match ch {
            b'+' => TokenKind::Plus,
            b'-' => {
                if self.advance_if(b'>') {
                    TokenKind::Arrow
                } else {
                    TokenKind::Minus
                }
            }
            b'*' => TokenKind::Star,
            b'%' => TokenKind::Percent,
            b'^' => TokenKind::Caret,
            b'/' => {
                if self.advance_if(b'/') {
                    TokenKind::FloorDiv
                } else {
                    TokenKind::Slash
                }
            }
            b'#' => TokenKind::Hash,
            b'&' => TokenKind::Ampersand,
            b'~' => {
                if self.advance_if(b'=') {
                    TokenKind::NotEqual
                } else {
                    TokenKind::Tilde
                }
            }
            b'?' => TokenKind::Question,
            b'|' => TokenKind::Pipe,
            b'=' => {
                if self.advance_if(b'=') {
                    TokenKind::EqualEqual
                } else {
                    TokenKind::Equal
                }
            }
            b'<' => {
                if self.advance_if(b'=') {
                    TokenKind::LessEqual
                } else if self.advance_if(b'<') {
                    TokenKind::ShiftLeft
                } else {
                    TokenKind::Less
                }
            }
            b'>' => {
                if self.advance_if(b'=') {
                    TokenKind::GreaterEqual
                } else if self.advance_if(b'>') {
                    TokenKind::ShiftRight
                } else {
                    TokenKind::Greater
                }
            }
            b'(' => TokenKind::LeftParen,
            b')' => TokenKind::RightParen,
            b'{' => TokenKind::LeftBrace,
            b'}' => TokenKind::RightBrace,
            b']' => TokenKind::RightBracket,
            b':' => {
                if self.advance_if(b':') {
                    TokenKind::DoubleColon
                } else {
                    TokenKind::Colon
                }
            }
            b';' => TokenKind::Semicolon,
            b',' => TokenKind::Comma,
            b'.' => {
                if self.advance_if(b'.') {
                    if self.advance_if(b'.') {
                        TokenKind::DotDotDot
                    } else {
                        TokenKind::DotDot
                    }
                } else {
                    TokenKind::Dot
                }
            }
            _ => {
                self.skip_continuation_bytes();
                self.error(LexerErrorKind::UnexpectedCharacter, start);
                TokenKind::Error
            }
        };

        self.token_from(kind, start)
    }

    // Identifiers and keywords
    fn lex_name(&mut self) -> Token {
        let start = self.position;

        self.advance();

        while matches!(self.current(), Some(ch) if ch.is_ascii_alphanumeric() || ch == b'_') {
            self.advance();
        }

        let text = &self.source[start..self.position];

        let kind = match text {
            b"and" => TokenKind::And,
            b"break" => TokenKind::Break,
            b"do" => TokenKind::Do,
            b"else" => TokenKind::Else,
            b"elseif" => TokenKind::ElseIf,
            b"end" => TokenKind::End,
            b"false" => TokenKind::False,
            b"for" => TokenKind::For,
            b"function" => TokenKind::Function,
            b"goto" => TokenKind::Goto,
            b"if" => TokenKind::If,
            b"in" => TokenKind::In,
            b"local" => TokenKind::Local,
            b"nil" => TokenKind::Nil,
            b"not" => TokenKind::Not,
            b"or" => TokenKind::Or,
            b"repeat" => TokenKind::Repeat,
            b"return" => TokenKind::Return,
            b"then" => TokenKind::Then,
            b"true" => TokenKind::True,
            b"until" => TokenKind::Until,
            b"while" => TokenKind::While,
            _ => TokenKind::Identifier,
        };

        self.token_from(kind, start)
    }

    // Short strings and escapes
    // `quote` is the opening `"` or `'`; the string closes with the same one.
    fn lex_short_string(&mut self, quote: u8) -> Token {
        let start = self.position;
        self.advance(); // opening quote

        loop {
            if self.at_line_end() {
                self.error(LexerErrorKind::UnterminatedString, start);
                return self.token_from(TokenKind::Error, start);
            }

            match self.current() {
                Some(ch) if ch == quote => {
                    self.advance();
                    return self.token_from(TokenKind::String, start);
                }
                Some(b'\\') => self.consume_escape(),
                _ => {
                    self.advance();
                }
            }
        }
    }

    // An escape that runs into the end of a line reports nothing:
    // the string reports `UnterminatedString` instead.
    fn consume_escape(&mut self) {
        let start = self.position;
        self.advance(); // backslash

        let Some(ch) = self.current() else {
            return;
        };

        match ch {
            b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' | b'"' | b'\'' => {
                self.advance();
            }
            b'\n' => {
                self.advance();
                self.advance_if(b'\r');
            }
            b'\r' => {
                self.advance();
                self.advance_if(b'\n');
            }
            b'z' => {
                self.advance();
                self.skip_whitespace();
            }
            b'x' => self.consume_hex_escape(start),
            b'u' => self.consume_unicode_escape(start),
            ch if ch.is_ascii_digit() => self.consume_decimal_escape(start),
            _ => {
                self.advance();
                self.skip_continuation_bytes();
                self.error(LexerErrorKind::InvalidEscapeSequence, start);
            }
        }
    }

    fn consume_decimal_escape(&mut self, start: usize) {
        let mut value: u16 = 0;

        for _ in 0..3 {
            let Some(digit) = self.current().and_then(|ch| char::from(ch).to_digit(10)) else {
                break;
            };

            value = value * 10 + digit as u16;
            self.advance();
        }

        if value > 255 {
            self.error(LexerErrorKind::InvalidEscapeSequence, start);
        }
    }

    fn consume_hex_escape(&mut self, start: usize) {
        self.advance(); // x

        for _ in 0..2 {
            if self.at_line_end() {
                return;
            }

            if !self.current().is_some_and(|ch| ch.is_ascii_hexdigit()) {
                self.error(LexerErrorKind::InvalidEscapeSequence, start);
                return;
            }

            self.advance();
        }
    }

    fn consume_unicode_escape(&mut self, start: usize) {
        self.advance(); // u

        if !self.advance_if(b'{') {
            self.error(LexerErrorKind::InvalidUnicodeEscape, start);
            return;
        }

        let mut value: u32 = 0;
        let mut digits = 0;

        while let Some(digit) = self.current().and_then(|ch| char::from(ch).to_digit(16)) {
            value = value.saturating_mul(16).saturating_add(digit);
            digits += 1;
            self.advance();
        }

        if self.advance_if(b'}') {
            // Any value below 2^31, surrogates included.
            if digits == 0 || value >= 0x8000_0000 {
                self.error(LexerErrorKind::InvalidUnicodeEscape, start);
            }
        } else if self.at_line_end() {
        } else if digits == 0 {
            self.error(LexerErrorKind::InvalidUnicodeEscape, start);
        } else {
            self.error(LexerErrorKind::UnterminatedUnicodeEscape, start);
        }
    }

    // Token stream
    fn next_token(&mut self) -> Option<Token> {
        if self.emitted_eof {
            return None;
        }

        self.skip_trivia();

        let Some(ch) = self.current() else {
            self.emitted_eof = true;
            return Some(self.token_from(TokenKind::Eof, self.position));
        };

        let token = match ch {
            ch if ch.is_ascii_digit() => self.lex_number(),
            ch if ch.is_ascii_alphabetic() || ch == b'_' => self.lex_name(),
            b'"' | b'\'' => self.lex_short_string(ch),
            // '.5' is a number, but '.', '..', and '...' stay punctuation.
            b'.' if matches!(self.peek(1), Some(ch) if ch.is_ascii_digit()) => self.lex_number(),
            _ => self.lex_symbol(ch),
        };

        Some(token)
    }

    // Errors
    fn error(&mut self, kind: LexerErrorKind, start: usize) {
        let span = self.span_from(start);
        self.errors.push(LexerError::new(kind, span));
    }

    /// The errors found so far.
    pub fn into_errors(self) -> Vec<LexerError> {
        self.errors
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_token()
    }
}

/// Lexes the whole source.
pub fn lex<S: AsRef<[u8]> + ?Sized>(source: &S) -> LexResult {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.by_ref().collect();
    LexResult {
        tokens,
        errors: lexer.into_errors(),
    }
}
