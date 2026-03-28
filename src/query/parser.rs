use super::ast::{Expr, Op, Order, Query, Step};
use super::lexer::{tokenize, Token};

/// Recursive descent parser for jx query strings.
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    /// Look at the current token without consuming it.
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    /// Consume the current token and return it.
    fn advance(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        self.pos += 1;
        tok
    }

    /// Consume the current token if it matches `expected`, otherwise error.
    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        let tok = self.peek().clone();
        if std::mem::discriminant(&tok) == std::mem::discriminant(expected) {
            self.advance();
            Ok(())
        } else {
            Err(format!("expected {:?}, got {:?}", expected, tok))
        }
    }

    /// True if we've reached end of input.
    fn at_end(&self) -> bool {
        matches!(self.peek(), Token::Eof)
    }

    /// True if the current token is a pipe or EOF — marks end of a pipeline step.
    fn at_step_boundary(&self) -> bool {
        matches!(self.peek(), Token::Pipe | Token::Eof)
    }

    // ── Top-level ────────────────────────────────────────────

    fn parse_query(&mut self) -> Result<Query, String> {
        if self.at_end() {
            return Err("empty query".into());
        }

        let mut steps = Vec::new();
        steps.push(self.parse_step()?);

        while matches!(self.peek(), Token::Pipe) {
            self.advance(); // consume |
            steps.push(self.parse_step()?);
        }

        if !self.at_end() {
            return Err(format!("unexpected token {:?}", self.peek()));
        }

        Ok(Query { steps })
    }

    fn parse_step(&mut self) -> Result<Step, String> {
        match self.peek().clone() {
            Token::Dot => self.parse_dot_step(),
            Token::Where => self.parse_where(),
            Token::SortBy => self.parse_sort_by(),
            Token::Limit => self.parse_limit(),
            Token::First => self.parse_first(),
            Token::LBrace => self.parse_select(),
            Token::Reverse => {
                self.advance();
                Ok(Step::Reverse)
            }
            Token::Flatten => {
                self.advance();
                Ok(Step::Flatten)
            }
            Token::Count => {
                self.advance();
                Ok(Step::Count)
            }
            other => Err(format!("unexpected token at start of step: {:?}", other)),
        }
    }

    // ── Dot-prefixed steps: Identity, Field, Index, Iterate ──

    fn parse_dot_step(&mut self) -> Result<Step, String> {
        self.advance(); // consume Dot

        match self.peek() {
            Token::LBracket => {
                self.advance(); // consume [
                if matches!(self.peek(), Token::RBracket) {
                    self.advance(); // consume ]
                    Ok(Step::Iterate)
                } else {
                    // Index
                    let num = self.expect_number()?;
                    let idx = num as i64;
                    self.expect(&Token::RBracket)?;
                    Ok(Step::Index(idx))
                }
            }
            Token::Ident(_) => {
                let mut segments = Vec::new();
                if let Token::Ident(name) = self.advance() {
                    segments.push(name);
                }
                // Collect chained .field.field
                while matches!(self.peek(), Token::Dot) {
                    // peek ahead: Dot followed by Ident means continued field path
                    if self.pos + 1 < self.tokens.len() {
                        if let Token::Ident(_) = &self.tokens[self.pos + 1] {
                            self.advance(); // consume Dot
                            if let Token::Ident(name) = self.advance() {
                                segments.push(name);
                            }
                            continue;
                        }
                    }
                    break;
                }
                Ok(Step::Field(segments))
            }
            // Just "." by itself
            _ => Ok(Step::Identity),
        }
    }

    // ── where EXPR ───────────────────────────────────────────

    fn parse_where(&mut self) -> Result<Step, String> {
        self.advance(); // consume "where"
        if self.at_step_boundary() {
            return Err("expected expression after 'where'".into());
        }
        let expr = self.parse_expr()?;
        Ok(Step::Where(expr))
    }

    // ── sort_by EXPR [asc|desc] ──────────────────────────────

    fn parse_sort_by(&mut self) -> Result<Step, String> {
        self.advance(); // consume "sort_by"
        let expr = self.parse_primary()?;
        let order = if matches!(self.peek(), Token::Desc) {
            self.advance();
            Order::Desc
        } else if matches!(self.peek(), Token::Asc) {
            self.advance();
            Order::Asc
        } else {
            Order::Asc
        };
        Ok(Step::SortBy(expr, order))
    }

    // ── limit N ──────────────────────────────────────────────

    fn parse_limit(&mut self) -> Result<Step, String> {
        self.advance(); // consume "limit"
        if self.at_step_boundary() {
            return Err("expected number after 'limit'".into());
        }
        let n = self.expect_number()?;
        Ok(Step::Limit(n as usize))
    }

    // ── first [N] ────────────────────────────────────────────

    fn parse_first(&mut self) -> Result<Step, String> {
        self.advance(); // consume "first"
        if self.at_step_boundary() {
            return Ok(Step::First(1));
        }
        match self.peek() {
            Token::NumberLit(_) => {
                let n = self.expect_number()?;
                Ok(Step::First(n as usize))
            }
            _ => Ok(Step::First(1)),
        }
    }

    // ── {field, alias: expr, ...} ────────────────────────────

    fn parse_select(&mut self) -> Result<Step, String> {
        self.advance(); // consume {
        let mut fields = Vec::new();

        while !matches!(self.peek(), Token::RBrace) {
            if !fields.is_empty() {
                self.expect(&Token::Comma)?;
            }

            // Could be `name` (shorthand) or `alias: expr`
            match self.peek().clone() {
                Token::Ident(name) => {
                    self.advance();
                    if matches!(self.peek(), Token::Colon) {
                        self.advance(); // consume :
                        let expr = self.parse_expr()?;
                        fields.push((name, expr));
                    } else {
                        // Shorthand: {name} means {name: .name}
                        fields.push((name.clone(), Expr::Field(vec![name])));
                    }
                }
                other => return Err(format!("expected field name in select, got {:?}", other)),
            }
        }
        self.expect(&Token::RBrace)?;
        Ok(Step::Select(fields))
    }

    // ── Expression parsing (operator precedence) ─────────────

    /// Entry point for expression parsing.
    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    /// Lowest precedence: `or`
    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Token::Or) {
            self.advance();
            let right = self.parse_and()?;
            left = Expr::BinOp(Box::new(left), Op::Or, Box::new(right));
        }
        Ok(left)
    }

    /// `and`
    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;
        while matches!(self.peek(), Token::And) {
            self.advance();
            let right = self.parse_comparison()?;
            left = Expr::BinOp(Box::new(left), Op::And, Box::new(right));
        }
        Ok(left)
    }

    /// Comparison: `==`, `!=`, `>`, `<`, `>=`, `<=`
    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_addition()?;
        loop {
            let op = match self.peek() {
                Token::Eq => Op::Eq,
                Token::Ne => Op::Ne,
                Token::Gt => Op::Gt,
                Token::Lt => Op::Lt,
                Token::Ge => Op::Ge,
                Token::Le => Op::Le,
                _ => break,
            };
            self.advance();
            let right = self.parse_addition()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    /// Addition/subtraction: `+`, `-`
    fn parse_addition(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match self.peek() {
                Token::Plus => Op::Add,
                Token::Minus => Op::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplication()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    /// Multiplication/division: `*`, `/`
    fn parse_multiplication(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Token::Star => Op::Mul,
                Token::Slash => Op::Div,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    /// Unary: `not`
    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek(), Token::Not) {
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::Not(Box::new(expr)));
        }
        self.parse_primary()
    }

    /// Primary expressions: field, literal, paren group, function call
    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Token::Dot => {
                self.advance(); // consume dot
                let mut segments = Vec::new();
                // Collect .field.field... path
                while let Token::Ident(_) = self.peek() {
                    if let Token::Ident(name) = self.advance() {
                        segments.push(name);
                    }
                    if matches!(self.peek(), Token::Dot) {
                        // Check if next after dot is an ident (continued field path)
                        if self.pos + 1 < self.tokens.len() {
                            if let Token::Ident(_) = &self.tokens[self.pos + 1] {
                                self.advance(); // consume dot
                                continue;
                            }
                        }
                        break;
                    }
                    break;
                }
                if segments.is_empty() {
                    return Err("expected field name after '.'".into());
                }
                Ok(Expr::Field(segments))
            }
            Token::NumberLit(n) => {
                self.advance();
                let val = if n.fract() == 0.0 && n.abs() < i64::MAX as f64 {
                    serde_json::Value::Number(
                        serde_json::Number::from_f64(n)
                            .unwrap_or_else(|| serde_json::Number::from(n as i64)),
                    )
                } else {
                    serde_json::Value::Number(
                        serde_json::Number::from_f64(n).expect("invalid float"),
                    )
                };
                Ok(Expr::Literal(val))
            }
            Token::StringLit(s) => {
                self.advance();
                Ok(Expr::Literal(serde_json::Value::String(s)))
            }
            Token::True => {
                self.advance();
                Ok(Expr::Literal(serde_json::Value::Bool(true)))
            }
            Token::False => {
                self.advance();
                Ok(Expr::Literal(serde_json::Value::Bool(false)))
            }
            Token::Null => {
                self.advance();
                Ok(Expr::Literal(serde_json::Value::Null))
            }
            Token::LParen => {
                self.advance(); // consume (
                let expr = self.parse_expr()?;
                self.expect(&Token::RParen)?;
                Ok(expr)
            }
            Token::Ident(name) => {
                // Could be function call: ident(args...)
                self.advance();
                if matches!(self.peek(), Token::LParen) {
                    self.advance(); // consume (
                    let mut args = Vec::new();
                    while !matches!(self.peek(), Token::RParen) {
                        if !args.is_empty() {
                            self.expect(&Token::Comma)?;
                        }
                        args.push(self.parse_expr()?);
                    }
                    self.expect(&Token::RParen)?;
                    Ok(Expr::FuncCall(name, args))
                } else {
                    // Bare ident — treat as field shorthand (no dot prefix)
                    Ok(Expr::Field(vec![name]))
                }
            }
            other => Err(format!("unexpected token in expression: {:?}", other)),
        }
    }

    // ── Helpers ──────────────────────────────────────────────

    fn expect_number(&mut self) -> Result<f64, String> {
        match self.advance() {
            Token::NumberLit(n) => Ok(n),
            other => Err(format!("expected number, got {:?}", other)),
        }
    }
}

/// Parse a jx query string into a Query AST.
///
/// Calls `tokenize()` internally, then runs recursive descent parsing.
pub fn parse(input: &str) -> Result<Query, String> {
    let tokens = tokenize(input)?;
    let mut parser = Parser::new(tokens);
    parser.parse_query()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Safety: parser must correctly transform token streams into AST.
    // Why: wrong parse = wrong query execution.

    #[test]
    fn parse_identity() {
        let q = parse(".").unwrap();
        assert_eq!(q.steps, vec![Step::Identity]);
    }

    #[test]
    fn parse_single_field() {
        let q = parse(".name").unwrap();
        assert_eq!(q.steps, vec![Step::Field(vec!["name".into()])]);
    }

    #[test]
    fn parse_nested_field() {
        let q = parse(".user.name").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Field(vec!["user".into(), "name".into()])]
        );
    }

    #[test]
    fn parse_index() {
        let q = parse(".[0]").unwrap();
        assert_eq!(q.steps, vec![Step::Index(0)]);
    }

    #[test]
    fn parse_negative_index() {
        let q = parse(".[-1]").unwrap();
        assert_eq!(q.steps, vec![Step::Index(-1)]);
    }

    #[test]
    fn parse_iterate() {
        let q = parse(".[]").unwrap();
        assert_eq!(q.steps, vec![Step::Iterate]);
    }

    #[test]
    fn parse_pipe_iterate_field() {
        let q = parse(".[] | .name").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Iterate, Step::Field(vec!["name".into()])]
        );
    }

    #[test]
    fn parse_where_gt() {
        let q = parse("where .age > 30").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Where(Expr::BinOp(
                Box::new(Expr::Field(vec!["age".into()])),
                Op::Gt,
                Box::new(Expr::Literal(json!(30.0))),
            ))]
        );
    }

    #[test]
    fn parse_where_and() {
        let q = parse(r#"where .age > 18 and .city == "NYC""#).unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Where(Expr::BinOp(
                Box::new(Expr::BinOp(
                    Box::new(Expr::Field(vec!["age".into()])),
                    Op::Gt,
                    Box::new(Expr::Literal(json!(18.0))),
                )),
                Op::And,
                Box::new(Expr::BinOp(
                    Box::new(Expr::Field(vec!["city".into()])),
                    Op::Eq,
                    Box::new(Expr::Literal(json!("NYC"))),
                )),
            ))]
        );
    }

    #[test]
    fn parse_where_not() {
        let q = parse("where not .deleted").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Where(Expr::Not(Box::new(Expr::Field(vec![
                "deleted".into()
            ]))))]
        );
    }

    #[test]
    fn parse_sort_by_desc() {
        let q = parse("sort_by .age desc").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::SortBy(Expr::Field(vec!["age".into()]), Order::Desc)]
        );
    }

    #[test]
    fn parse_sort_by_default_asc() {
        let q = parse("sort_by .name").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::SortBy(Expr::Field(vec!["name".into()]), Order::Asc)]
        );
    }

    #[test]
    fn parse_limit() {
        let q = parse("limit 5").unwrap();
        assert_eq!(q.steps, vec![Step::Limit(5)]);
    }

    #[test]
    fn parse_first_with_count() {
        let q = parse("first 3").unwrap();
        assert_eq!(q.steps, vec![Step::First(3)]);
    }

    #[test]
    fn parse_first_default() {
        let q = parse("first").unwrap();
        assert_eq!(q.steps, vec![Step::First(1)]);
    }

    #[test]
    fn parse_select_shorthand() {
        let q = parse("{name, age}").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Select(vec![
                ("name".into(), Expr::Field(vec!["name".into()])),
                ("age".into(), Expr::Field(vec!["age".into()])),
            ])]
        );
    }

    #[test]
    fn parse_select_with_rename() {
        let q = parse("{full_name: .name}").unwrap();
        assert_eq!(
            q.steps,
            vec![Step::Select(vec![(
                "full_name".into(),
                Expr::Field(vec!["name".into()])
            )])]
        );
    }

    #[test]
    fn parse_reverse() {
        let q = parse("reverse").unwrap();
        assert_eq!(q.steps, vec![Step::Reverse]);
    }

    #[test]
    fn parse_flatten() {
        let q = parse("flatten").unwrap();
        assert_eq!(q.steps, vec![Step::Flatten]);
    }

    #[test]
    fn parse_count() {
        let q = parse("count").unwrap();
        assert_eq!(q.steps, vec![Step::Count]);
    }

    #[test]
    fn parse_full_pipeline() {
        let q = parse(".[] | where .age > 30 | {name} | limit 5").unwrap();
        assert_eq!(
            q.steps,
            vec![
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::Field(vec!["age".into()])),
                    Op::Gt,
                    Box::new(Expr::Literal(json!(30.0))),
                )),
                Step::Select(vec![("name".into(), Expr::Field(vec!["name".into()]))]),
                Step::Limit(5),
            ]
        );
    }

    #[test]
    fn parse_error_empty_input() {
        let err = parse("").unwrap_err();
        assert!(err.contains("empty"), "expected empty error, got: {}", err);
    }

    #[test]
    fn parse_error_where_no_expr() {
        let err = parse("where").unwrap_err();
        assert!(
            err.contains("expression") || err.contains("expected"),
            "got: {}",
            err
        );
    }

    #[test]
    fn parse_error_limit_no_number() {
        let err = parse("limit").unwrap_err();
        assert!(
            err.contains("number") || err.contains("expected"),
            "got: {}",
            err
        );
    }
}
