/// Query pipeline step — one operation in a `|`-separated chain.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `.` — pass input through unchanged
    Identity,
    /// `.name` or `.user.name` — extract a field (dotted path)
    Field(Vec<String>),
    /// `.[0]` or `.[-1]` — index into an array
    Index(i64),
    /// `.[]` — iterate all elements of an array
    Iterate,
    /// `where EXPR` — keep items matching a condition
    Where(Expr),
    /// `sort_by EXPR asc/desc` — sort items
    SortBy(Expr, Order),
    /// `limit N` — take first N items
    Limit(usize),
    /// `first N?` — take first N (default 1)
    First(usize),
    /// `{name, age}` or `{full_name: .first + " " + .last}` — construct object
    Select(Vec<(String, Expr)>),
    /// `reverse` — reverse array order
    Reverse,
    /// `flatten` — flatten nested arrays one level
    Flatten,
    /// `count` — return number of items
    Count,
}

/// Expression — used inside `where`, `sort_by`, `{...}`, etc.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// `.field.path` — field access as path segments
    Field(Vec<String>),
    /// Literal value: number, string, bool, null
    Literal(serde_json::Value),
    /// `expr OP expr` — binary operation
    BinOp(Box<Expr>, Op, Box<Expr>),
    /// `not expr` — logical negation
    Not(Box<Expr>),
    /// `func(args...)` — function call: len, upper, lower, etc.
    FuncCall(String, Vec<Expr>),
}

/// Binary operator
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    // Comparison
    Eq, // ==
    Ne, // !=
    Gt, // >
    Lt, // <
    Ge, // >=
    Le, // <=
    // Arithmetic
    Add, // +
    Sub, // -
    Mul, // *
    Div, // /
    // Logical
    And, // and
    Or,  // or
}

/// Sort order
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Asc,
    Desc,
}

/// A parsed query — a sequence of pipeline steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub steps: Vec<Step>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Safety: AST types must be constructable for all Phase 1 syntax.
    // Why: if a syntax element can't be represented in the AST, it can't be parsed or executed.

    #[test]
    fn step_covers_all_navigation() {
        let steps = vec![
            Step::Identity,
            Step::Field(vec!["name".into()]),
            Step::Field(vec!["user".into(), "name".into()]),
            Step::Index(0),
            Step::Index(-1),
            Step::Iterate,
        ];
        assert_eq!(steps.len(), 6);
    }

    #[test]
    fn step_covers_all_filtering() {
        let steps = vec![
            Step::Where(Expr::Literal(json!(true))),
            Step::Limit(10),
            Step::First(1),
        ];
        assert_eq!(steps.len(), 3);
    }

    #[test]
    fn step_covers_all_transforms() {
        let steps = vec![
            Step::SortBy(Expr::Field(vec!["age".into()]), Order::Desc),
            Step::Select(vec![("name".into(), Expr::Field(vec!["name".into()]))]),
            Step::Reverse,
            Step::Flatten,
            Step::Count,
        ];
        assert_eq!(steps.len(), 5);
    }

    #[test]
    fn expr_covers_all_expression_types() {
        let exprs = vec![
            Expr::Field(vec!["age".into()]),
            Expr::Literal(json!(42)),
            Expr::Literal(json!("hello")),
            Expr::Literal(json!(true)),
            Expr::Literal(json!(null)),
            Expr::BinOp(
                Box::new(Expr::Field(vec!["age".into()])),
                Op::Gt,
                Box::new(Expr::Literal(json!(30))),
            ),
            Expr::Not(Box::new(Expr::Field(vec!["deleted".into()]))),
            Expr::FuncCall("len".into(), vec![Expr::Field(vec!["items".into()])]),
        ];
        assert_eq!(exprs.len(), 8);
    }

    #[test]
    fn op_covers_all_operators() {
        let ops = vec![
            Op::Eq,
            Op::Ne,
            Op::Gt,
            Op::Lt,
            Op::Ge,
            Op::Le,
            Op::Add,
            Op::Sub,
            Op::Mul,
            Op::Div,
            Op::And,
            Op::Or,
        ];
        assert_eq!(ops.len(), 12);
    }

    #[test]
    fn query_is_a_sequence_of_steps() {
        let q = Query {
            steps: vec![
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::Field(vec!["age".into()])),
                    Op::Gt,
                    Box::new(Expr::Literal(json!(30))),
                )),
                Step::Select(vec![("name".into(), Expr::Field(vec!["name".into()]))]),
                Step::Limit(5),
            ],
        };
        assert_eq!(q.steps.len(), 4);
    }

    #[test]
    fn nested_expr_for_complex_conditions() {
        // where .age > 18 and .city == "NYC"
        let expr = Expr::BinOp(
            Box::new(Expr::BinOp(
                Box::new(Expr::Field(vec!["age".into()])),
                Op::Gt,
                Box::new(Expr::Literal(json!(18))),
            )),
            Op::And,
            Box::new(Expr::BinOp(
                Box::new(Expr::Field(vec!["city".into()])),
                Op::Eq,
                Box::new(Expr::Literal(json!("NYC"))),
            )),
        );
        // Must be constructable — compiler proves it
        match &expr {
            Expr::BinOp(_, Op::And, _) => {}
            _ => panic!("expected And expression"),
        }
    }

    #[test]
    fn select_with_computed_fields() {
        // {name, full: .first + " " + .last}
        let select = Step::Select(vec![
            ("name".into(), Expr::Field(vec!["name".into()])),
            (
                "full".into(),
                Expr::BinOp(
                    Box::new(Expr::BinOp(
                        Box::new(Expr::Field(vec!["first".into()])),
                        Op::Add,
                        Box::new(Expr::Literal(json!(" "))),
                    )),
                    Op::Add,
                    Box::new(Expr::Field(vec!["last".into()])),
                ),
            ),
        ]);
        match &select {
            Step::Select(fields) => assert_eq!(fields.len(), 2),
            _ => panic!("expected Select"),
        }
    }
}
