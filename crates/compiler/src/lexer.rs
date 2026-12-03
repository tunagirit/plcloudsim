//! Turns source text into tokens. Keywords are case-insensitive, as in IEC 61131-3.
//!
//! Besides standard ST, a few Siemens SCL conventions are accepted:
//! `#local` variable prefixes, `"quoted"` identifiers, `REGION` titles and
//! `{ ... }` attribute blocks (skipped like comments).

use crate::diagnostic::{Diagnostics, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Int(i128),
    Real(f64),
    Str(String),
    /// `T#1s500ms`, in milliseconds.
    Duration(i64),
    /// The type part of a typed literal: `INT#` or `Color#`.
    TypePrefix(String),
    /// A direct address after `%`, e.g. `IX0.0`, `QB0`, `VW100`, `AIW0`.
    Direct(String),

    // Keywords
    Program,
    EndProgram,
    Function,
    EndFunction,
    FunctionBlock,
    EndFunctionBlock,
    Var,
    VarInput,
    VarOutput,
    VarInOut,
    VarTemp,
    VarGlobal,
    EndVar,
    Constant,
    Retain,
    NonRetain,
    Type,
    EndType,
    Struct,
    EndStruct,
    Array,
    Of,
    Begin,
    If,
    Then,
    Elsif,
    Else,
    EndIf,
    Case,
    EndCase,
    For,
    To,
    By,
    Do,
    EndFor,
    While,
    EndWhile,
    Repeat,
    Until,
    EndRepeat,
    Exit,
    Continue,
    Return,
    Region,
    EndRegion,
    True,
    False,
    And,
    Or,
    Xor,
    Not,
    Mod,

    // Punctuation and operators
    Assign,
    Arrow,
    Colon,
    Semicolon,
    Comma,
    Dot,
    DotDot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Star,
    Power,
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

const KEYWORDS: &[(&str, TokenKind)] = {
    use TokenKind as T;
    &[
        ("PROGRAM", T::Program),
        ("END_PROGRAM", T::EndProgram),
        ("FUNCTION", T::Function),
        ("END_FUNCTION", T::EndFunction),
        ("FUNCTION_BLOCK", T::FunctionBlock),
        ("END_FUNCTION_BLOCK", T::EndFunctionBlock),
        ("VAR", T::Var),
        ("VAR_INPUT", T::VarInput),
        ("VAR_OUTPUT", T::VarOutput),
        ("VAR_IN_OUT", T::VarInOut),
        ("VAR_TEMP", T::VarTemp),
        ("VAR_GLOBAL", T::VarGlobal),
        ("END_VAR", T::EndVar),
        ("CONSTANT", T::Constant),
        ("RETAIN", T::Retain),
        ("NON_RETAIN", T::NonRetain),
        ("TYPE", T::Type),
        ("END_TYPE", T::EndType),
        ("STRUCT", T::Struct),
        ("END_STRUCT", T::EndStruct),
        ("ARRAY", T::Array),
        ("OF", T::Of),
        ("BEGIN", T::Begin),
        ("IF", T::If),
        ("THEN", T::Then),
        ("ELSIF", T::Elsif),
        ("ELSE", T::Else),
        ("END_IF", T::EndIf),
        ("CASE", T::Case),
        ("END_CASE", T::EndCase),
        ("FOR", T::For),
        ("TO", T::To),
        ("BY", T::By),
        ("DO", T::Do),
        ("END_FOR", T::EndFor),
        ("WHILE", T::While),
        ("END_WHILE", T::EndWhile),
        ("REPEAT", T::Repeat),
        ("UNTIL", T::Until),
        ("END_REPEAT", T::EndRepeat),
        ("EXIT", T::Exit),
        ("CONTINUE", T::Continue),
        ("RETURN", T::Return),
        ("REGION", T::Region),
        ("END_REGION", T::EndRegion),
        ("TRUE", T::True),
        ("FALSE", T::False),
        ("AND", T::And),
        ("OR", T::Or),
        ("XOR", T::Xor),
        ("NOT", T::Not),
        ("MOD", T::Mod),
    ]
};

const PUNCTUATION: &[(&str, TokenKind)] = {
    use TokenKind as T;
    &[
        (":=", T::Assign),
        ("=>", T::Arrow),
        (":", T::Colon),
        (";", T::Semicolon),
        (",", T::Comma),
        (".", T::Dot),
        ("..", T::DotDot),
        ("(", T::LParen),
        (")", T::RParen),
        ("[", T::LBracket),
        ("]", T::RBracket),
        ("+", T::Plus),
        ("-", T::Minus),
        ("*", T::Star),
        ("**", T::Power),
        ("/", T::Slash),
        ("=", T::Eq),
        ("<>", T::Ne),
        ("<", T::Lt),
        ("<=", T::Le),
        (">", T::Gt),
        (">=", T::Ge),
        ("&", T::Ampersand),
    ]
};

impl TokenKind {
    /// Human-readable form for error messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(name) => format!("'{name}'"),
            TokenKind::Int(n) => format!("'{n}'"),
            TokenKind::Real(r) => format!("'{r}'"),
            TokenKind::Str(s) => format!("string '{s}'"),
            TokenKind::Duration(ms) => format!("'{}'", plcloudsim_core::format_duration(*ms)),
            TokenKind::TypePrefix(t) => format!("'{t}#'"),
            TokenKind::Eof => "end of file".to_string(),
            other => {
                let text = KEYWORDS
                    .iter()
                    .chain(PUNCTUATION)
                    .find(|(_, kind)| kind == other)
                    .map_or("?", |(text, _)| text);
                format!("'{text}'")
            }
        }
    }
}

fn keyword(upper: &str) -> Option<TokenKind> {
    KEYWORDS
        .iter()
        .find(|(text, _)| *text == upper)
        .map(|(_, kind)| kind.clone())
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

        let kind = match c {
            c if c.is_ascii_alphabetic() || c == '_' => lx.word(d),
            c if c.is_ascii_digit() => Some(lx.number(d)),
            '\'' => Some(lx.string(d)),
            '"' => lx.quoted_ident(d),
            '#' if lx
                .peek(1)
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_') =>
            {
                // Siemens SCL local variable: #name
                lx.pos += 1;
                lx.word(d)
            }
            '%' if lx.peek(1).is_some_and(|c| c.is_ascii_alphabetic()) => {
                lx.pos += 1;
                let from = lx.pos;
                lx.eat_while(|c| c.is_ascii_alphanumeric() || c == '.');
                let text: String = lx.chars[from..lx.pos].iter().map(|(_, c)| *c).collect();
                Some(TokenKind::Direct(text.to_ascii_uppercase()))
            }
            _ => lx.punct(d),
        };

        if let Some(kind) = kind {
            let span = Span::new(start, lx.offset());
            if kind == TokenKind::Region {
                // A REGION title runs to the end of the line.
                lx.eat_while(|c| c != '\n');
            }
            tokens.push(Token { kind, span });
        }
    }
}

/// Parses the text after `T#`, e.g. `1h30m`, `1.5s`, `-500ms`.
pub(crate) fn parse_duration(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase().replace('_', "");
    let (negative, mut rest) = match lower.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, lower.as_str()),
    };
    if rest.is_empty() {
        return None;
    }
    let mut total = 0.0_f64;
    while !rest.is_empty() {
        let digits = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        if digits == 0 {
            return None;
        }
        let amount: f64 = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let (factor, unit) = [
            ("ms", 1.0),
            ("us", 0.001),
            ("ns", 0.000_001),
            ("d", 86_400_000.0),
            ("h", 3_600_000.0),
            ("m", 60_000.0),
            ("s", 1_000.0),
        ]
        .into_iter()
        .find(|(unit, _)| rest.starts_with(unit))
        .map(|(unit, factor)| (factor, unit.len()))?;
        total += amount * factor;
        rest = &rest[unit..];
    }
    let ms = total.round() as i64;
    Some(if negative { -ms } else { ms })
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
                (Some('('), Some('*')) => self.skip_until(2, "*)", "comment", d),
                (Some('/'), Some('*')) => self.skip_until(2, "*/", "comment", d),
                // Pragmas and Siemens attributes: { S7_Optimized_Access := 'TRUE' }
                (Some('{'), _) => self.skip_until(1, "}", "attribute block", d),
                _ => return,
            }
        }
    }

    fn skip_until(&mut self, open_len: usize, close: &str, what: &str, d: &mut Diagnostics) {
        let start = self.offset();
        self.pos += open_len;
        let close: Vec<char> = close.chars().collect();
        loop {
            if (0..close.len()).all(|i| self.peek(i) == Some(close[i])) {
                self.pos += close.len();
                return;
            }
            if self.peek(0).is_none() {
                d.error(
                    Span::new(start, start + open_len),
                    format!("{what} is never closed"),
                );
                return;
            }
            self.pos += 1;
        }
    }

    /// Identifier, keyword or the start of a typed literal (`INT#`, `T#`).
    fn word(&mut self, d: &mut Diagnostics) -> Option<TokenKind> {
        let start = self.offset();
        self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        let text = self.text_from(start).to_string();
        let upper = text.to_ascii_uppercase();

        if self.peek(0) == Some('#') {
            self.pos += 1;
            match upper.as_str() {
                "T" | "TIME" => {
                    let body_start = self.offset();
                    if self.peek(0) == Some('-') {
                        self.pos += 1;
                    }
                    self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
                    let body = self.text_from(body_start).to_string();
                    return Some(match parse_duration(&body) {
                        Some(ms) => TokenKind::Duration(ms),
                        None => {
                            d.error(
                                Span::new(start, self.offset()),
                                format!(
                                    "invalid duration '{text}#{body}'; write e.g. T#1h30m, T#1.5s or T#500ms"
                                ),
                            );
                            TokenKind::Duration(0)
                        }
                    });
                }
                "LT" | "LTIME" | "D" | "DATE" | "TOD" | "TIME_OF_DAY" | "DT" | "DATE_AND_TIME" => {
                    self.eat_while(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
                    d.error(
                        Span::new(start, self.offset()),
                        format!("{upper} literals are not supported yet"),
                    );
                    return None;
                }
                _ => return Some(TokenKind::TypePrefix(text)),
            }
        }

        Some(keyword(&upper).unwrap_or(TokenKind::Ident(text)))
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
            return match i128::from_str_radix(&digits, base) {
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

    /// `'text'` with `$` escapes: `$'`, `$$`, `$N`/`$L` (newline), `$R`, `$T`, `$P`, `$hh`.
    fn string(&mut self, d: &mut Diagnostics) -> TokenKind {
        let start = self.offset();
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.peek(0) {
                None | Some('\n') => {
                    d.error(Span::new(start, self.offset()), "string is never closed");
                    break;
                }
                Some('\'') => {
                    self.pos += 1;
                    break;
                }
                Some('$') => {
                    let esc_start = self.offset();
                    self.pos += 1;
                    let c = self.peek(0).unwrap_or(' ');
                    self.pos += 1;
                    match c.to_ascii_uppercase() {
                        '$' => out.push('$'),
                        '\'' => out.push('\''),
                        '"' => out.push('"'),
                        'N' | 'L' => out.push('\n'),
                        'R' => out.push('\r'),
                        'T' => out.push('\t'),
                        'P' => out.push('\x0C'),
                        h if h.is_ascii_hexdigit() => {
                            let lo = self.peek(0).filter(char::is_ascii_hexdigit);
                            match lo {
                                Some(lo) => {
                                    self.pos += 1;
                                    let code =
                                        u8::from_str_radix(&format!("{h}{lo}"), 16).unwrap_or(b'?');
                                    out.push(char::from(code));
                                }
                                None => d.error(
                                    Span::new(esc_start, self.offset()),
                                    "invalid escape; write $hh with two hex digits",
                                ),
                            }
                        }
                        _ => d.error(
                            Span::new(esc_start, self.offset()),
                            format!("unknown escape '${c}'"),
                        ),
                    }
                }
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
        TokenKind::Str(out)
    }

    /// Siemens-style `"quoted identifier"`.
    fn quoted_ident(&mut self, d: &mut Diagnostics) -> Option<TokenKind> {
        let start = self.offset();
        self.pos += 1;
        let name_start = self.offset();
        self.eat_while(|c| c != '"' && c != '\n');
        let name = self.text_from(name_start).to_string();
        if self.peek(0) == Some('"') {
            self.pos += 1;
        } else {
            d.error(
                Span::new(start, self.offset()),
                "quoted identifier is never closed",
            );
        }
        if name.is_empty() {
            d.error(Span::new(start, self.offset()), "empty identifier");
            return None;
        }
        Some(TokenKind::Ident(name))
    }

    fn punct(&mut self, d: &mut Diagnostics) -> Option<TokenKind> {
        let start = self.offset();
        // Longest match first.
        for len in [2, 1] {
            let text: String = (0..len).filter_map(|i| self.peek(i)).collect();
            if text.chars().count() != len {
                continue;
            }
            if let Some((_, kind)) = PUNCTUATION.iter().find(|(p, _)| *p == text) {
                self.pos += len;
                return Some(kind.clone());
            }
        }
        let c = self.peek(0)?;
        self.pos += 1;
        d.error(
            Span::new(start, self.offset()),
            format!("unexpected character '{c}'"),
        );
        None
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

    fn ident(s: &str) -> TokenKind {
        T::Ident(s.into())
    }

    #[test]
    fn keywords_are_case_insensitive() {
        assert_eq!(kinds("if If IF"), [T::If, T::If, T::If, T::Eof]);
    }

    #[test]
    fn numbers() {
        assert_eq!(
            kinds("42 1_000 16#FF 2#1010 8#17 1.5 2.0E3 18446744073709551615"),
            [
                T::Int(42),
                T::Int(1000),
                T::Int(255),
                T::Int(10),
                T::Int(15),
                T::Real(1.5),
                T::Real(2000.0),
                T::Int(18_446_744_073_709_551_615),
                T::Eof
            ]
        );
    }

    #[test]
    fn ranges_are_not_reals() {
        assert_eq!(kinds("1..10"), [T::Int(1), T::DotDot, T::Int(10), T::Eof]);
    }

    #[test]
    fn durations() {
        assert_eq!(
            kinds("T#1s500ms TIME#1h30m t#0.5s T#-2s T#1d"),
            [
                T::Duration(1_500),
                T::Duration(5_400_000),
                T::Duration(500),
                T::Duration(-2_000),
                T::Duration(86_400_000),
                T::Eof
            ]
        );
    }

    #[test]
    fn typed_literals() {
        assert_eq!(
            kinds("INT#5 WORD#16#FF Color#Red"),
            [
                T::TypePrefix("INT".into()),
                T::Int(5),
                T::TypePrefix("WORD".into()),
                T::Int(255),
                T::TypePrefix("Color".into()),
                ident("Red"),
                T::Eof
            ]
        );
    }

    #[test]
    fn strings_with_escapes() {
        assert_eq!(
            kinds("'it$'s' 'a$$b' 'x$Ny' '$41'"),
            [
                T::Str("it's".into()),
                T::Str("a$b".into()),
                T::Str("x\ny".into()),
                T::Str("A".into()),
                T::Eof
            ]
        );
    }

    #[test]
    fn siemens_conventions() {
        assert_eq!(
            kinds("#Speed \"Motor DB\" { S7_Optimized_Access := 'TRUE' } REGION Motor control\nx"),
            [
                ident("Speed"),
                ident("Motor DB"),
                T::Region,
                ident("x"),
                T::Eof
            ]
        );
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(
            kinds("a (* one *) b /* two */ c // three\nd"),
            [ident("a"), ident("b"), ident("c"), ident("d"), T::Eof]
        );
    }

    #[test]
    fn operators() {
        assert_eq!(
            kinds(":= => <> <= >= < > = ** * . .. [ ]"),
            [
                T::Assign,
                T::Arrow,
                T::Ne,
                T::Le,
                T::Ge,
                T::Lt,
                T::Gt,
                T::Eq,
                T::Power,
                T::Star,
                T::Dot,
                T::DotDot,
                T::LBracket,
                T::RBracket,
                T::Eof
            ]
        );
    }

    #[test]
    fn describes_keywords_for_errors() {
        assert_eq!(T::EndIf.describe(), "'END_IF'");
        assert_eq!(T::Assign.describe(), "':='");
    }

    #[test]
    fn reports_unclosed_comment_and_string() {
        let mut d = Diagnostics::default();
        lex("a (* never closed", &mut d);
        assert!(!d.is_empty());

        let mut d = Diagnostics::default();
        lex("'open", &mut d);
        assert!(!d.is_empty());
    }
}
