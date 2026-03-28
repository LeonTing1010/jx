/// Token types produced by the lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Punctuation
    Dot,      // .
    Pipe,     // |
    LBracket, // [
    RBracket, // ]
    LBrace,   // {
    RBrace,   // }
    LParen,   // (
    RParen,   // )
    Comma,    // ,
    Colon,    // :

    // Operators
    Eq,    // ==
    Ne,    // !=
    Gt,    // >
    Lt,    // <
    Ge,    // >=
    Le,    // <=
    Plus,  // +
    Minus, // -
    Star,  // *
    Slash, // /

    // Keywords
    Where,
    SortBy,
    Limit,
    First,
    Last,
    Reverse,
    Flatten,
    Count,
    Asc,
    Desc,
    And,
    Or,
    Not,

    // Literals
    Ident(String),     // field name
    StringLit(String), // "hello" or 'hello'
    NumberLit(f64),    // 42, 3.14, -1
    True,
    False,
    Null,

    // End
    Eof,
}

/// Tokenize a jx query string into a sequence of tokens.
pub fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        // Skip whitespace
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Two-char operators
        if i + 1 < len {
            let two = &input[i..i + 2];
            let tok = match two {
                "==" => Some(Token::Eq),
                "!=" => Some(Token::Ne),
                ">=" => Some(Token::Ge),
                "<=" => Some(Token::Le),
                _ => None,
            };
            if let Some(t) = tok {
                tokens.push(t);
                i += 2;
                continue;
            }
        }

        // Single-char tokens
        let single = match ch {
            '.' => Some(Token::Dot),
            '|' => Some(Token::Pipe),
            '[' => Some(Token::LBracket),
            ']' => Some(Token::RBracket),
            '{' => Some(Token::LBrace),
            '}' => Some(Token::RBrace),
            '(' => Some(Token::LParen),
            ')' => Some(Token::RParen),
            ',' => Some(Token::Comma),
            ':' => Some(Token::Colon),
            '>' => Some(Token::Gt),
            '<' => Some(Token::Lt),
            '+' => Some(Token::Plus),
            '*' => Some(Token::Star),
            '/' => Some(Token::Slash),
            _ => None,
        };
        if let Some(t) = single {
            tokens.push(t);
            i += 1;
            continue;
        }

        // Minus: could be negative number or operator
        if ch == '-' {
            // Negative number: after [ or comparison operator, or start of input
            let prev_allows_neg = tokens.is_empty()
                || matches!(
                    tokens.last(),
                    Some(
                        Token::LBracket
                            | Token::Gt
                            | Token::Lt
                            | Token::Ge
                            | Token::Le
                            | Token::Eq
                            | Token::Ne
                            | Token::Pipe
                            | Token::Where
                            | Token::Plus
                            | Token::Minus
                            | Token::Star
                            | Token::Slash
                            | Token::LParen
                            | Token::Comma
                            | Token::And
                            | Token::Or
                            | Token::Not
                    )
                );
            if prev_allows_neg && i + 1 < len && chars[i + 1].is_ascii_digit() {
                let start = i;
                i += 1; // skip -
                while i < len && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let num_str = &input[start..i];
                let num: f64 = num_str
                    .parse()
                    .map_err(|_| format!("invalid number: {}", num_str))?;
                tokens.push(Token::NumberLit(num));
                continue;
            }
            tokens.push(Token::Minus);
            i += 1;
            continue;
        }

        // String literals
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let start = i;
            while i < len && chars[i] != quote {
                if chars[i] == '\\' {
                    i += 1; // skip escaped char
                }
                i += 1;
            }
            if i >= len {
                return Err(format!(
                    "unterminated string starting at position {}",
                    start - 1
                ));
            }
            let s: String = input[start..i].to_string();
            tokens.push(Token::StringLit(s));
            i += 1; // skip closing quote
            continue;
        }

        // Numbers
        if ch.is_ascii_digit() {
            let start = i;
            while i < len && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str = &input[start..i];
            let num: f64 = num_str
                .parse()
                .map_err(|_| format!("invalid number: {}", num_str))?;
            tokens.push(Token::NumberLit(num));
            continue;
        }

        // Identifiers and keywords
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word = &input[start..i];
            let tok = match word {
                "where" => Token::Where,
                "sort_by" => Token::SortBy,
                "limit" => Token::Limit,
                "first" => Token::First,
                "last" => Token::Last,
                "reverse" => Token::Reverse,
                "flatten" => Token::Flatten,
                "count" => Token::Count,
                "asc" => Token::Asc,
                "desc" => Token::Desc,
                "and" => Token::And,
                "or" => Token::Or,
                "not" => Token::Not,
                "true" => Token::True,
                "false" => Token::False,
                "null" => Token::Null,
                _ => Token::Ident(word.to_string()),
            };
            tokens.push(tok);
            continue;
        }

        return Err(format!("unexpected character '{}' at position {}", ch, i));
    }

    tokens.push(Token::Eof);
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Safety: lexer must correctly tokenize all jx syntax elements.
    // Why: wrong tokenization = wrong parse = wrong query results.

    #[test]
    fn tokenize_identity() {
        let tokens = tokenize(".").unwrap();
        assert_eq!(tokens, vec![Token::Dot, Token::Eof]);
    }

    #[test]
    fn tokenize_field_access() {
        let tokens = tokenize(".name").unwrap();
        assert_eq!(
            tokens,
            vec![Token::Dot, Token::Ident("name".into()), Token::Eof]
        );
    }

    #[test]
    fn tokenize_nested_field() {
        let tokens = tokenize(".user.name").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Dot,
                Token::Ident("user".into()),
                Token::Dot,
                Token::Ident("name".into()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_array_index() {
        let tokens = tokenize(".[0]").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Dot,
                Token::LBracket,
                Token::NumberLit(0.0),
                Token::RBracket,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_iterate() {
        let tokens = tokenize(".[]").unwrap();
        assert_eq!(
            tokens,
            vec![Token::Dot, Token::LBracket, Token::RBracket, Token::Eof]
        );
    }

    #[test]
    fn tokenize_pipe() {
        let tokens = tokenize(".[] | .name").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Dot,
                Token::LBracket,
                Token::RBracket,
                Token::Pipe,
                Token::Dot,
                Token::Ident("name".into()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_where_with_comparison() {
        let tokens = tokenize("where .age > 30").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Dot,
                Token::Ident("age".into()),
                Token::Gt,
                Token::NumberLit(30.0),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_sort_by() {
        let tokens = tokenize("sort_by .name desc").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::SortBy,
                Token::Dot,
                Token::Ident("name".into()),
                Token::Desc,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_limit() {
        let tokens = tokenize("limit 10").unwrap();
        assert_eq!(
            tokens,
            vec![Token::Limit, Token::NumberLit(10.0), Token::Eof]
        );
    }

    #[test]
    fn tokenize_select_fields() {
        let tokens = tokenize("{name, age}").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::LBrace,
                Token::Ident("name".into()),
                Token::Comma,
                Token::Ident("age".into()),
                Token::RBrace,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_string_literal_double() {
        let tokens = tokenize(r#"where .name == "alice""#).unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Dot,
                Token::Ident("name".into()),
                Token::Eq,
                Token::StringLit("alice".into()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_string_literal_single() {
        let tokens = tokenize("where .name == 'bob'").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Dot,
                Token::Ident("name".into()),
                Token::Eq,
                Token::StringLit("bob".into()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_logical_operators() {
        let tokens = tokenize("where .a > 1 and .b < 10").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Dot,
                Token::Ident("a".into()),
                Token::Gt,
                Token::NumberLit(1.0),
                Token::And,
                Token::Dot,
                Token::Ident("b".into()),
                Token::Lt,
                Token::NumberLit(10.0),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_not() {
        let tokens = tokenize("where not .deleted").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Not,
                Token::Dot,
                Token::Ident("deleted".into()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_negative_number() {
        let tokens = tokenize(".[-1]").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Dot,
                Token::LBracket,
                Token::NumberLit(-1.0),
                Token::RBracket,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_boolean_and_null() {
        let tokens = tokenize("where .active == true").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Where,
                Token::Dot,
                Token::Ident("active".into()),
                Token::Eq,
                Token::True,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_all_keywords() {
        for (input, expected) in [
            ("where", Token::Where),
            ("sort_by", Token::SortBy),
            ("limit", Token::Limit),
            ("first", Token::First),
            ("last", Token::Last),
            ("reverse", Token::Reverse),
            ("flatten", Token::Flatten),
            ("count", Token::Count),
            ("asc", Token::Asc),
            ("desc", Token::Desc),
            ("and", Token::And),
            ("or", Token::Or),
            ("not", Token::Not),
            ("true", Token::True),
            ("false", Token::False),
            ("null", Token::Null),
        ] {
            let tokens = tokenize(input).unwrap();
            assert_eq!(tokens, vec![expected, Token::Eof], "failed for: {}", input);
        }
    }

    #[test]
    fn tokenize_function_call() {
        let tokens = tokenize("len(.items)").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Ident("len".into()),
                Token::LParen,
                Token::Dot,
                Token::Ident("items".into()),
                Token::RParen,
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_complex_pipeline() {
        let tokens = tokenize(".[] | where .age > 30 | {name} | limit 5").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Dot,
                Token::LBracket,
                Token::RBracket,
                Token::Pipe,
                Token::Where,
                Token::Dot,
                Token::Ident("age".into()),
                Token::Gt,
                Token::NumberLit(30.0),
                Token::Pipe,
                Token::LBrace,
                Token::Ident("name".into()),
                Token::RBrace,
                Token::Pipe,
                Token::Limit,
                Token::NumberLit(5.0),
                Token::Eof
            ]
        );
    }

    #[test]
    fn tokenize_comparison_operators() {
        for (input, expected) in [
            ("==", Token::Eq),
            ("!=", Token::Ne),
            (">=", Token::Ge),
            ("<=", Token::Le),
            (">", Token::Gt),
            ("<", Token::Lt),
        ] {
            let tokens = tokenize(input).unwrap();
            assert_eq!(tokens, vec![expected, Token::Eof], "failed for: {}", input);
        }
    }

    #[test]
    fn tokenize_arithmetic_operators() {
        for (input, expected) in [
            ("+", Token::Plus),
            ("-", Token::Minus),
            ("*", Token::Star),
            ("/", Token::Slash),
        ] {
            let tokens = tokenize(input).unwrap();
            assert_eq!(tokens, vec![expected, Token::Eof], "failed for: {}", input);
        }
    }

    #[test]
    fn tokenize_float_number() {
        let tokens = tokenize("3.14").unwrap();
        assert_eq!(tokens, vec![Token::NumberLit(3.14), Token::Eof]);
    }

    #[test]
    fn tokenize_select_with_rename() {
        let tokens = tokenize("{full_name: .name}").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::LBrace,
                Token::Ident("full_name".into()),
                Token::Colon,
                Token::Dot,
                Token::Ident("name".into()),
                Token::RBrace,
                Token::Eof
            ]
        );
    }
}
