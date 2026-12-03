//! Turns source text into tokens. Keywords are case-insensitive, as in IEC 61131-3.

use crate::diagnostic::{Diagnostics, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Int(i64),
    Real(f64),

    // Keywords
    Program,
    EndProgram,
    Var,
    VarInput,
    VarOutput,
    EndVar,
    If,
    Then,
    Elsif,
    Else,
    EndIf,
    True,
    False,
    And,
    Or,
    Xor,
    Not,
    Mod,

    // Punctuation and operators
    Assign,
    Colon,
    Semicolon,
    Comma,
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Ampersand,

    Eof,
}

impl TokenKind {
    /// Human-readable form for error messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(name) => format!("'{name}'"),
            TokenKind::Int(n) => format!("'{n}'"),
            TokenKind::Real(r) => format!("'{r}'"),
            TokenKind::Eof => "end of file".to_string(),
            other => format!("'{}'", other.text()),
        }
    }

    fn text(&self) -> &'static str {
        use TokenKind as T;
        match self {
            T::Program => "PROGRAM",
            T::EndProgram => "END_PROGRAM",
            T::Var => "VAR",
            T::VarInput => "VAR_INPUT",
            T::VarOutput => "VAR_OUTPUT",
            T::EndVar => "END_VAR",
            T::If => "IF",
            T::Then => "THEN",
            T::Elsif => "ELSIF",
            T::Else => "ELSE",
            T::EndIf => "END_IF",
            T::True => "TRUE",
            T::False => "FALSE",
            T::And => "AND",
            T::Or => "OR",
            T::Xor => "XOR",
            T::Not => "NOT",
            T::Mod => "MOD",
            T::Assign => ":=",
            T::Colon => ":",
            T::Semicolon => ";",
            T::Comma => ",",
            T::LParen => "(",
            T::RParen => ")",
            T::Plus => "+",
            T::Minus => "-",
            T::Star => "*",
            T::Slash => "/",
            T::Eq => "=",
            T::Ne => "<>",
            T::Lt => "<",
            T::Le => "<=",
            T::Gt => ">",
            T::Ge => ">=",
            T::Ampersand => "&",
            T::Ident(_) | T::Int(_) | T::Real(_) | T::Eof => "",
        }
    }
}

fn keyword(upper: &str) -> Option<TokenKind> {
    use TokenKind as T;
    Some(match upper {
        "PROGRAM" => T::Program,
        "END_PROGRAM" => T::EndProgram,
        "VAR" => T::Var,
        "VAR_INPUT" => T::VarInput,
        "VAR_OUTPUT" => T::VarOutput,
        "END_VAR" => T::EndVar,
        "IF" => T::If,
        "THEN" => T::Then,
        "ELSIF" => T::Elsif,
        "ELSE" => T::Else,
        "END_IF" => T::EndIf,
        "TRUE" => T::True,
        "FALSE" => T::False,
        "AND" => T::And,
        "OR" => T::Or,
        "XOR" => T::Xor,
        "NOT" => T::Not,
        "MOD" => T::Mod,
        _ => return None,
    })
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Tokenizes `src`. The result always ends with an `Eof` token.
pub fn lex(src: &str, d: &mut Diagnostics) -> Vec<Token> {
    let mut lx = Lexer {
        src,
        chars: src.char_indices().collect(),
        pos: 0,
    };
    let mut tokens = Vec::new();

    loop {
        lx.skip_trivia(d);
        let start = lx.offset();
        let Some(c) = lx.peek(0) else {
            tokens.push(Token {
                kind: TokenKind::Eof,
                span: Span::new(start, start),
            });
            return tokens;
        };

        let kind = if c.is_ascii_alphabetic() || c == '_' {
            Some(lx.ident())
        } else if c.is_ascii_digit() {
            Some(lx.number(d))
        } else {
            lx.punct(d)
        };

        if let Some(kind) = kind {
            tokens.push(Token {
                kind,
                span: Span::new(start, lx.offset()),
            });
        }
    }
}

struct Lexer<'a> {
    src: &'a str,
    chars: Vec<(usize, char)>,
    pos: usize,
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).map(|&(_, c)| c)
    }

    fn offset(&self) -> usize {
        self.chars
            .get(self.pos)
            .map_or(self.src.len(), |&(offset, _)| offset)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.pos += 1;
        Some(c)
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek(0) == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_while(&mut self, pred: impl Fn(char) -> bool) {
        while self.peek(0).is_some_and(&pred) {
            self.pos += 1;
        }
    }

    fn text_from(&self, start: usize) -> &str {
        &self.src[start..self.offset()]
    }

    fn skip_trivia(&mut self, d: &mut Diagnostics) {
        loop {
            match (self.peek(0), self.peek(1)) {
                (Some(c), _) if c.is_whitespace() => self.pos += 1,
                (Some('/'), Some('/')) => self.eat_while(|c| c != '\n'),
                (Some('('), Some('*')) => self.block_comment(')', d),
                (Some('/'), Some('*')) => self.block_comment('/', d),
                _ => return,
            }
        }
    }

    /// Skips `(* ... *)` or `/* ... */`; `close` is the character after `*`.
    fn block_comment(&mut self, close: char, d: &mut Diagnostics) {
        let start = self.offset();
        self.pos += 2;
        loop {
            match (self.peek(0), self.peek(1)) {
                (Some('*'), Some(c)) if c == close => {
                    self.pos += 2;
                    return;
                }
                (Some(_), _) => self.pos += 1,
                (None, _) => {
                    d.error(Span::new(start, start + 2), "comment is never closed");
                    return;
                }
            }
        }
    }

    fn ident(&mut self) -> TokenKind {
        let start = self.offset();
        self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        let text = self.text_from(start);
        keyword(&text.to_ascii_uppercase()).unwrap_or_else(|| TokenKind::Ident(text.to_string()))
    }

    fn number(&mut self, d: &mut Diagnostics) -> TokenKind {
        let start = self.offset();
        let is_digit = |c: char| c.is_ascii_digit() || c == '_';
        self.eat_while(is_digit);

        // Based integer: 2#1010, 8#17, 16#FF
        if self.peek(0) == Some('#') {
            let base_text = self.text_from(start).replace('_', "");
            let base = match base_text.as_str() {
                "2" => 2,
                "8" => 8,
                "16" => 16,
                _ => {
                    d.error(
                        Span::new(start, self.offset()),
                        format!("unsupported number base '{base_text}'; use 2#, 8# or 16#"),
                    );
                    10
                }
            };
            self.pos += 1;
            let digits_start = self.offset();
            self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
            let digits = self.text_from(digits_start).replace('_', "");
            return match i64::from_str_radix(&digits, base) {
                Ok(n) => TokenKind::Int(n),
                Err(_) => {
                    d.error(
                        Span::new(start, self.offset()),
                        format!("invalid base-{base} number"),
                    );
                    TokenKind::Int(0)
                }
            };
        }

        // Real: 1.5, 2.0E3, 1_000.25e-2
        if self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
            self.eat_while(is_digit);
            if matches!(self.peek(0), Some('e' | 'E')) {
                let save = self.pos;
                self.pos += 1;
                if matches!(self.peek(0), Some('+' | '-')) {
                    self.pos += 1;
                }
                if self.peek(0).is_some_and(|c| c.is_ascii_digit()) {
                    self.eat_while(is_digit);
                } else {
                    self.pos = save;
                }
            }
            let text = self.text_from(start).replace('_', "");
            return match text.parse() {
                Ok(r) => TokenKind::Real(r),
                Err(_) => {
                    d.error(Span::new(start, self.offset()), "invalid real number");
                    TokenKind::Real(0.0)
                }
            };
        }

        let text = self.text_from(start).replace('_', "");
        match text.parse() {
            Ok(n) => TokenKind::Int(n),
            Err(_) => {
                d.error(
                    Span::new(start, self.offset()),
                    "integer literal is too large",
                );
                TokenKind::Int(0)
            }
        }
    }

    fn punct(&mut self, d: &mut Diagnostics) -> Option<TokenKind> {
        use TokenKind as T;
        let start = self.offset();
        let c = self.bump()?;
        Some(match c {
            ':' if self.eat('=') => T::Assign,
            ':' => T::Colon,
            ';' => T::Semicolon,
            ',' => T::Comma,
            '(' => T::LParen,
            ')' => T::RParen,
            '+' => T::Plus,
            '-' => T::Minus,
            '*' => T::Star,
            '/' => T::Slash,
            '=' => T::Eq,
            '&' => T::Ampersand,
            '<' if self.eat('>') => T::Ne,
            '<' if self.eat('=') => T::Le,
            '<' => T::Lt,
            '>' if self.eat('=') => T::Ge,
            '>' => T::Gt,
            other => {
                d.error(
                    Span::new(start, self.offset()),
                    format!("unexpected character '{other}'"),
                );
                return None;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind as T;

    fn kinds(src: &str) -> Vec<TokenKind> {
        let mut d = Diagnostics::default();
        let tokens = lex(src, &mut d);
        assert!(d.is_empty(), "unexpected lexer errors");
        tokens.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn keywords_are_case_insensitive() {
        assert_eq!(kinds("if If IF"), [T::If, T::If, T::If, T::Eof]);
    }

    #[test]
    fn numbers() {
        assert_eq!(
            kinds("42 1_000 16#FF 2#1010 8#17 1.5 2.0E3"),
            [
                T::Int(42),
                T::Int(1000),
                T::Int(255),
                T::Int(10),
                T::Int(15),
                T::Real(1.5),
                T::Real(2000.0),
                T::Eof
            ]
        );
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(
            kinds("a (* one *) b /* two */ c // three\nd"),
            [
                T::Ident("a".into()),
                T::Ident("b".into()),
                T::Ident("c".into()),
                T::Ident("d".into()),
                T::Eof
            ]
        );
    }

    #[test]
    fn operators() {
        assert_eq!(
            kinds(":= <> <= >= < > ="),
            [T::Assign, T::Ne, T::Le, T::Ge, T::Lt, T::Gt, T::Eq, T::Eof]
        );
    }

    #[test]
    fn reports_unclosed_comment() {
        let mut d = Diagnostics::default();
        lex("a (* never closed", &mut d);
        assert!(!d.is_empty());
    }
}
