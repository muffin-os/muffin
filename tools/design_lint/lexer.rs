#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token<'a> {
    /// A keyword is also an identifier. A raw identifier is without its `r#`.
    Identifier(&'a str),
    Number(&'a str),
    /// The text between the quotation marks. The escapes are not decoded.
    StringLiteral(&'a str),
    Punctuation(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocatedToken<'a> {
    pub token: Token<'a>,
    pub line_number: usize,
}

const MULTI_CHARACTER_PUNCTUATION: &[&str] =
    &["..=", "..", "::", "==", "!=", "<=", ">=", "->", "=>"];

/// Comments, character literals, byte literals, and lifetimes give no token.
pub fn tokenize(source: &str) -> Vec<LocatedToken<'_>> {
    let mut tokens = Vec::new();
    let mut unread = source;
    let mut line_number = 1;
    while let Some(lexeme) = Lexeme::at_start_of(unread) {
        if let Some(token) = lexeme.token {
            tokens.push(LocatedToken { token, line_number });
        }
        let text = &unread[..unread.len() - lexeme.rest.len()];
        line_number += text.matches('\n').count();
        unread = lexeme.rest;
    }
    tokens
}

struct Lexeme<'a> {
    token: Option<Token<'a>>,
    rest: &'a str,
}

impl<'a> Lexeme<'a> {
    fn at_start_of(source: &'a str) -> Option<Self> {
        let first = source.chars().next()?;
        if let Some(comment) = source.strip_prefix("//") {
            return Some(Self::without_token(
                comment.trim_start_matches(|c: char| c != '\n'),
            ));
        }
        if let Some(comment) = source.strip_prefix("/*") {
            return Some(Self::without_token(after_block_comment(comment)));
        }
        if let Some((contents, rest)) = split_string_literal(source) {
            return Some(Self::with_token(Token::StringLiteral(contents), rest));
        }
        if let Some(after_quote) = source
            .strip_prefix("b'")
            .or_else(|| source.strip_prefix('\''))
        {
            return Some(Self::without_token(after_character_or_lifetime(
                after_quote,
            )));
        }
        if first.is_whitespace() {
            return Some(Self::without_token(source.trim_start()));
        }
        if first.is_ascii_digit() {
            let (number, rest) = split_number(source);
            return Some(Self::with_token(Token::Number(number), rest));
        }
        if first == '_' || first.is_alphabetic() {
            let (identifier, rest) = split_word(source.strip_prefix("r#").unwrap_or(source));
            return Some(Self::with_token(Token::Identifier(identifier), rest));
        }
        let len_bytes = MULTI_CHARACTER_PUNCTUATION
            .iter()
            .find(|mark| source.starts_with(**mark))
            .map_or(first.len_utf8(), |mark| mark.len());
        let (mark, rest) = source.split_at(len_bytes);
        Some(Self::with_token(Token::Punctuation(mark), rest))
    }

    fn with_token(token: Token<'a>, rest: &'a str) -> Self {
        Self {
            token: Some(token),
            rest,
        }
    }

    fn without_token(rest: &'a str) -> Self {
        Self { token: None, rest }
    }
}

fn split_word(source: &str) -> (&str, &str) {
    let len_bytes = source
        .find(|c: char| c != '_' && !c.is_alphanumeric())
        .unwrap_or(source.len());
    source.split_at(len_bytes)
}

fn split_number(source: &str) -> (&str, &str) {
    let (_, after_integer) = split_word(source);
    let rest = match after_integer.strip_prefix('.') {
        // The point in `0..4` and in `1.max(2)` is not a part of the number.
        Some(fraction) if fraction.starts_with(|c: char| c.is_ascii_digit()) => {
            split_word(fraction).1
        }
        _ => after_integer,
    };
    source.split_at(source.len() - rest.len())
}

fn after_block_comment(after_opening: &str) -> &str {
    let mut rest = after_opening;
    // Rust permits a block comment in a block comment.
    let mut open_comment_count = 1;
    while open_comment_count > 0 {
        if let Some(after) = rest.strip_prefix("/*") {
            open_comment_count += 1;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("*/") {
            open_comment_count -= 1;
            rest = after;
        } else {
            let mut characters = rest.chars();
            if characters.next().is_none() {
                break;
            }
            rest = characters.as_str();
        }
    }
    rest
}

fn split_string_literal(source: &str) -> Option<(&str, &str)> {
    let unprefixed = source.strip_prefix(['b', 'c']).unwrap_or(source);
    if let Some(raw) = unprefixed.strip_prefix('r') {
        let after_hashes = raw.trim_start_matches('#');
        let hashes = &raw[..raw.len() - after_hashes.len()];
        let after_quote = after_hashes.strip_prefix('"')?;
        let closing = format!("\"{hashes}");
        return Some(
            after_quote
                .split_once(&closing)
                .unwrap_or((after_quote, "")),
        );
    }
    let after_quote = unprefixed.strip_prefix('"')?;
    let mut is_escaped = false;
    let is_closing_quote = |c: char| {
        let is_closing = c == '"' && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        is_closing
    };
    Some(
        after_quote
            .split_once(is_closing_quote)
            .unwrap_or((after_quote, "")),
    )
}

fn after_character_or_lifetime(after_quote: &str) -> &str {
    let mut characters = after_quote.chars();
    if characters.next() == Some('\\') {
        // The quotation mark in the middle of `'\''` does not end the literal.
        characters.next();
        return characters
            .as_str()
            .split_once('\'')
            .map_or("", |(_, rest)| rest);
    }
    characters
        .as_str()
        .strip_prefix('\'')
        .unwrap_or_else(|| split_word(after_quote).1)
}

#[cfg(test)]
mod tests {
    use super::Token::{Identifier, Number, Punctuation, StringLiteral};
    use super::*;

    fn unlocated_tokens(source: &str) -> Vec<Token<'_>> {
        tokenize(source)
            .into_iter()
            .map(|located| located.token)
            .collect()
    }

    #[test]
    fn given_literals_numbers_and_punctuation_when_tokenized_then_their_tokens() {
        for (source, expected) in [
            (
                r#""a \" b" c"#,
                vec![StringLiteral(r#"a \" b"#), Identifier("c")],
            ),
            (r#""\\" c"#, vec![StringLiteral(r"\\"), Identifier("c")]),
            (
                r###"r#"a "b" \"# br"c" cr"d""###,
                vec![
                    StringLiteral(r#"a "b" \"#),
                    StringLiteral("c"),
                    StringLiteral("d"),
                ],
            ),
            (r#"b"a" c"b""#, vec![StringLiteral("a"), StringLiteral("b")]),
            ("r#type rate", vec![Identifier("type"), Identifier("rate")]),
            (r"'\'' '\u{1F}' '\\' '#' '\n' x", vec![Identifier("x")]),
            (r"b'a' b'\'' b", vec![Identifier("b")]),
            ("&'a str", vec![Punctuation("&"), Identifier("str")]),
            ("'static", vec![]),
            (
                "0..4 1.max 4.0_f32 0xFF_u8",
                vec![
                    Number("0"),
                    Punctuation(".."),
                    Number("4"),
                    Number("1"),
                    Punctuation("."),
                    Identifier("max"),
                    Number("4.0_f32"),
                    Number("0xFF_u8"),
                ],
            ),
            (
                "a::b == c = d",
                vec![
                    Identifier("a"),
                    Punctuation("::"),
                    Identifier("b"),
                    Punctuation("=="),
                    Identifier("c"),
                    Punctuation("="),
                    Identifier("d"),
                ],
            ),
        ] {
            assert_eq!(unlocated_tokens(source), expected, "{source}");
        }
    }

    #[test]
    fn given_comments_and_multiline_strings_when_tokenized_then_correct_line_numbers() {
        let source = "// \"a\n/* b /* c\n*/ ' \" */ d\n\"e\nf\" g // h";

        let lines: Vec<_> = tokenize(source)
            .into_iter()
            .map(|located| (located.token, located.line_number))
            .collect();

        assert_eq!(
            lines,
            [
                (Identifier("d"), 3),
                (StringLiteral("e\nf"), 4),
                (Identifier("g"), 5),
            ]
        );
    }

    #[test]
    fn given_literal_or_comment_without_an_end_when_tokenized_then_it_takes_the_rest() {
        assert_eq!(unlocated_tokens("\"a é"), [StringLiteral("a é")]);
        assert_eq!(unlocated_tokens("r#\"a\""), [StringLiteral("a\"")]);
        assert_eq!(unlocated_tokens("/* é"), []);
        assert_eq!(unlocated_tokens("'"), []);
        assert_eq!(unlocated_tokens("'\\"), []);
    }
}
