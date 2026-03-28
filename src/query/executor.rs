use serde_json::Value;

use super::ast::{Expr, Op, Order, Step};

/// Execute a pipeline of steps against an input JSON value.
///
/// Each step transforms the intermediate `Vec<Value>`, starting from `[input]`.
/// Returns the final results or an error description.
pub fn execute(steps: &[Step], input: Value) -> Result<Vec<Value>, String> {
    let mut results = vec![input];
    for step in steps {
        results = apply_step(step, results)?;
    }
    Ok(results)
}

fn apply_step(step: &Step, input: Vec<Value>) -> Result<Vec<Value>, String> {
    match step {
        Step::Identity => Ok(input),

        Step::Field(path) => {
            let mut out = Vec::new();
            for val in &input {
                out.push(resolve_path(val, path));
            }
            Ok(out)
        }

        Step::Index(idx) => {
            let mut out = Vec::new();
            for val in &input {
                match val {
                    Value::Array(arr) => {
                        let resolved = if *idx < 0 {
                            let len = arr.len() as i64;
                            (len + idx) as usize
                        } else {
                            *idx as usize
                        };
                        if resolved < arr.len() {
                            out.push(arr[resolved].clone());
                        } else {
                            out.push(Value::Null);
                        }
                    }
                    _ => out.push(Value::Null),
                }
            }
            Ok(out)
        }

        Step::Iterate => {
            let mut out = Vec::new();
            for val in input {
                match val {
                    Value::Array(arr) => out.extend(arr),
                    Value::Object(map) => {
                        for (_, v) in map {
                            out.push(v);
                        }
                    }
                    other => out.push(other),
                }
            }
            Ok(out)
        }

        Step::Where(expr) => {
            let mut out = Vec::new();
            for val in &input {
                let result = eval_expr(expr, val)?;
                if is_truthy(&result) {
                    out.push(val.clone());
                }
            }
            Ok(out)
        }

        Step::Limit(n) => Ok(input.into_iter().take(*n).collect()),

        Step::First(n) => Ok(input.into_iter().take(*n).collect()),

        Step::SortBy(expr, order) => {
            let mut items = input;
            // Pre-evaluate sort keys, propagating errors
            let mut keyed: Vec<(Value, Value)> = Vec::with_capacity(items.len());
            for item in items.drain(..) {
                let key = eval_expr(expr, &item)?;
                keyed.push((key, item));
            }
            keyed.sort_by(|(a, _), (b, _)| cmp_values(a, b));
            if *order == Order::Desc {
                keyed.reverse();
            }
            Ok(keyed.into_iter().map(|(_, v)| v).collect())
        }

        Step::Select(fields) => {
            let mut out = Vec::new();
            for val in &input {
                let mut obj = serde_json::Map::new();
                for (name, expr) in fields {
                    let v = eval_expr(expr, val)?;
                    obj.insert(name.clone(), v);
                }
                out.push(Value::Object(obj));
            }
            Ok(out)
        }

        Step::Reverse => {
            let mut out = input;
            out.reverse();
            Ok(out)
        }

        Step::Flatten => {
            // Flatten one level of nesting: expand each array element,
            // then expand any sub-arrays one more level.
            let mut expanded = Vec::new();
            for val in input {
                match val {
                    Value::Array(arr) => {
                        for item in arr {
                            match item {
                                Value::Array(inner) => expanded.extend(inner),
                                other => expanded.push(other),
                            }
                        }
                    }
                    other => expanded.push(other),
                }
            }
            Ok(expanded)
        }

        Step::Count => {
            // Count the total number of items. If the input is a single array,
            // count its elements (not the wrapper vec length).
            let count = if input.len() == 1 {
                match &input[0] {
                    Value::Array(arr) => arr.len(),
                    _ => input.len(),
                }
            } else {
                input.len()
            };
            Ok(vec![Value::from(count as u64)])
        }
    }
}

/// Resolve a dotted field path on a value, returning null for missing keys.
fn resolve_path(val: &Value, path: &[String]) -> Value {
    let mut current = val;
    for key in path {
        match current {
            Value::Object(map) => match map.get(key) {
                Some(v) => current = v,
                None => return Value::Null,
            },
            _ => return Value::Null,
        }
    }
    current.clone()
}

/// Evaluate an expression against a single value.
fn eval_expr(expr: &Expr, value: &Value) -> Result<Value, String> {
    match expr {
        Expr::Field(path) => Ok(resolve_path(value, path)),

        Expr::Literal(v) => Ok(v.clone()),

        Expr::BinOp(left, op, right) => {
            let l = eval_expr(left, value)?;
            let r = eval_expr(right, value)?;
            apply_op(&l, op, &r)
        }

        Expr::Not(inner) => {
            let v = eval_expr(inner, value)?;
            Ok(Value::Bool(!is_truthy(&v)))
        }

        Expr::FuncCall(name, args) => {
            let evaluated: Vec<Value> = args
                .iter()
                .map(|a| eval_expr(a, value))
                .collect::<Result<_, _>>()?;
            call_func(name, &evaluated)
        }
    }
}

/// Apply a binary operator to two values.
fn apply_op(left: &Value, op: &Op, right: &Value) -> Result<Value, String> {
    match op {
        // Comparison operators
        Op::Eq => Ok(Value::Bool(values_equal(left, right))),
        Op::Ne => Ok(Value::Bool(!values_equal(left, right))),
        Op::Gt => Ok(Value::Bool(
            cmp_values(left, right) == std::cmp::Ordering::Greater,
        )),
        Op::Lt => Ok(Value::Bool(
            cmp_values(left, right) == std::cmp::Ordering::Less,
        )),
        Op::Ge => Ok(Value::Bool(
            cmp_values(left, right) != std::cmp::Ordering::Less,
        )),
        Op::Le => Ok(Value::Bool(
            cmp_values(left, right) != std::cmp::Ordering::Greater,
        )),

        // Arithmetic operators
        Op::Add => add_values(left, right),
        Op::Sub => numeric_op(left, right, |a, b| a - b),
        Op::Mul => numeric_op(left, right, |a, b| a * b),
        Op::Div => {
            let a = as_f64(left).ok_or("left operand of / is not a number")?;
            let b = as_f64(right).ok_or("right operand of / is not a number")?;
            if b == 0.0 {
                return Err("division by zero".into());
            }
            Ok(number_to_value(a / b))
        }

        // Logical operators
        Op::And => Ok(Value::Bool(is_truthy(left) && is_truthy(right))),
        Op::Or => Ok(Value::Bool(is_truthy(left) || is_truthy(right))),
    }
}

/// Add: numbers add, strings concatenate.
fn add_values(left: &Value, right: &Value) -> Result<Value, String> {
    // String concatenation if either side is a string
    if left.is_string() || right.is_string() {
        let ls = value_to_string(left);
        let rs = value_to_string(right);
        return Ok(Value::String(ls + &rs));
    }
    numeric_op(left, right, |a, b| a + b)
}

/// Apply a numeric binary operation.
fn numeric_op(left: &Value, right: &Value, f: fn(f64, f64) -> f64) -> Result<Value, String> {
    let a = as_f64(left).ok_or_else(|| format!("not a number: {left}"))?;
    let b = as_f64(right).ok_or_else(|| format!("not a number: {right}"))?;
    Ok(number_to_value(f(a, b)))
}

/// Convert a numeric result to a Value, preferring integer when exact.
fn number_to_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < (i64::MAX as f64) {
        Value::from(n as i64)
    } else {
        Value::from(n)
    }
}

/// Extract f64 from a JSON number.
fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// Convert a value to a display string (for concatenation).
fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        _ => v.to_string(),
    }
}

/// Compare two values for ordering. Numbers compare numerically, strings lexicographically.
fn cmp_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => match (a.as_str(), b.as_str()) {
            (Some(x), Some(y)) => x.cmp(y),
            _ => std::cmp::Ordering::Equal,
        },
    }
}

/// Check equality of two JSON values.
fn values_equal(a: &Value, b: &Value) -> bool {
    a == b
}

/// Truthiness: null, false, 0, "" -> false; everything else -> true.
fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Built-in function dispatch.
fn call_func(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "len" | "length" => {
            if args.len() != 1 {
                return Err(format!("len() expects 1 argument, got {}", args.len()));
            }
            match &args[0] {
                Value::Array(a) => Ok(Value::from(a.len() as u64)),
                Value::String(s) => Ok(Value::from(s.len() as u64)),
                Value::Object(m) => Ok(Value::from(m.len() as u64)),
                _ => Err(format!("len() not supported on {}", args[0])),
            }
        }
        _ => Err(format!("unknown function: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ========== Navigation ==========

    #[test]
    fn identity_passes_through() {
        let result = execute(&[Step::Identity], json!({"a": 1})).unwrap();
        assert_eq!(result, vec![json!({"a": 1})]);
    }

    #[test]
    fn field_extracts_top_level() {
        let result = execute(
            &[Step::Field(vec!["name".into()])],
            json!({"name": "Alice"}),
        )
        .unwrap();
        assert_eq!(result, vec![json!("Alice")]);
    }

    #[test]
    fn field_extracts_nested() {
        let result = execute(
            &[Step::Field(vec!["user".into(), "name".into()])],
            json!({"user": {"name": "Bob"}}),
        )
        .unwrap();
        assert_eq!(result, vec![json!("Bob")]);
    }

    #[test]
    fn index_positive() {
        let result = execute(&[Step::Index(1)], json!([10, 20, 30])).unwrap();
        assert_eq!(result, vec![json!(20)]);
    }

    #[test]
    fn index_negative() {
        let result = execute(&[Step::Index(-1)], json!([10, 20, 30])).unwrap();
        assert_eq!(result, vec![json!(30)]);
    }

    #[test]
    fn iterate_array() {
        let result = execute(&[Step::Iterate], json!([1, 2, 3])).unwrap();
        assert_eq!(result, vec![json!(1), json!(2), json!(3)]);
    }

    // ========== Filtering ==========

    #[test]
    fn where_filters_by_comparison() {
        let data = json!([{"age": 30}, {"age": 25}]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::Field(vec!["age".into()])),
                    Op::Gt,
                    Box::new(Expr::Literal(json!(28))),
                )),
            ],
            data,
        )
        .unwrap();
        assert_eq!(result, vec![json!({"age": 30})]);
    }

    #[test]
    fn where_string_eq() {
        let data = json!([
            {"name": "Alice", "age": 30},
            {"name": "Bob", "age": 25}
        ]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::Field(vec!["name".into()])),
                    Op::Eq,
                    Box::new(Expr::Literal(json!("Alice"))),
                )),
            ],
            data,
        )
        .unwrap();
        assert_eq!(result, vec![json!({"name": "Alice", "age": 30})]);
    }

    #[test]
    fn where_and() {
        let data = json!([
            {"age": 30, "score": 80},
            {"age": 25, "score": 90},
            {"age": 35, "score": 70}
        ]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::BinOp(
                        Box::new(Expr::Field(vec!["age".into()])),
                        Op::Gt,
                        Box::new(Expr::Literal(json!(26))),
                    )),
                    Op::And,
                    Box::new(Expr::BinOp(
                        Box::new(Expr::Field(vec!["score".into()])),
                        Op::Lt,
                        Box::new(Expr::Literal(json!(85))),
                    )),
                )),
            ],
            data,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                json!({"age": 30, "score": 80}),
                json!({"age": 35, "score": 70}),
            ]
        );
    }

    #[test]
    fn where_not() {
        let data = json!([
            {"name": "Alice", "deleted": false},
            {"name": "Bob", "deleted": true},
            {"name": "Carol", "deleted": false}
        ]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Where(Expr::Not(Box::new(Expr::Field(vec!["deleted".into()])))),
            ],
            data,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                json!({"name": "Alice", "deleted": false}),
                json!({"name": "Carol", "deleted": false}),
            ]
        );
    }

    #[test]
    fn limit_truncates() {
        let result = execute(&[Step::Iterate, Step::Limit(2)], json!([1, 2, 3, 4, 5])).unwrap();
        assert_eq!(result, vec![json!(1), json!(2)]);
    }

    #[test]
    fn first_takes_n() {
        let result = execute(&[Step::Iterate, Step::First(1)], json!([1, 2, 3])).unwrap();
        assert_eq!(result, vec![json!(1)]);
    }

    // ========== Transforms ==========

    #[test]
    fn sort_by_asc() {
        let data = json!([{"age": 30}, {"age": 20}, {"age": 25}]);
        let result = execute(
            &[
                Step::Iterate,
                Step::SortBy(Expr::Field(vec!["age".into()]), Order::Asc),
            ],
            data,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![json!({"age": 20}), json!({"age": 25}), json!({"age": 30})]
        );
    }

    #[test]
    fn sort_by_desc() {
        let data = json!([{"age": 30}, {"age": 20}, {"age": 25}]);
        let result = execute(
            &[
                Step::Iterate,
                Step::SortBy(Expr::Field(vec!["age".into()]), Order::Desc),
            ],
            data,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![json!({"age": 30}), json!({"age": 25}), json!({"age": 20})]
        );
    }

    #[test]
    fn select_projects_fields() {
        let data = json!({"name": "A", "age": 30, "city": "NYC"});
        let result = execute(
            &[Step::Select(vec![(
                "name".into(),
                Expr::Field(vec!["name".into()]),
            )])],
            data,
        )
        .unwrap();
        assert_eq!(result, vec![json!({"name": "A"})]);
    }

    #[test]
    fn select_on_iterated_array() {
        let data = json!([
            {"name": "A", "age": 30},
            {"name": "B", "age": 25}
        ]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Select(vec![("name".into(), Expr::Field(vec!["name".into()]))]),
            ],
            data,
        )
        .unwrap();
        assert_eq!(result, vec![json!({"name": "A"}), json!({"name": "B"})]);
    }

    #[test]
    fn reverse_order() {
        let result = execute(&[Step::Iterate, Step::Reverse], json!([1, 2, 3])).unwrap();
        assert_eq!(result, vec![json!(3), json!(2), json!(1)]);
    }

    #[test]
    fn flatten_nested_arrays() {
        let result = execute(&[Step::Flatten], json!([[1, 2], [3, 4]])).unwrap();
        assert_eq!(result, vec![json!(1), json!(2), json!(3), json!(4)]);
    }

    #[test]
    fn count_items() {
        let result = execute(&[Step::Count], json!([1, 2, 3])).unwrap();
        assert_eq!(result, vec![json!(3)]);
    }

    // ========== Arithmetic in expressions ==========

    #[test]
    fn select_with_arithmetic() {
        let data = json!({"price": 10, "quantity": 3});
        let result = execute(
            &[Step::Select(vec![(
                "total".into(),
                Expr::BinOp(
                    Box::new(Expr::Field(vec!["price".into()])),
                    Op::Mul,
                    Box::new(Expr::Field(vec!["quantity".into()])),
                ),
            )])],
            data,
        )
        .unwrap();
        assert_eq!(result, vec![json!({"total": 30})]);
    }

    // ========== Full pipeline ==========

    #[test]
    fn full_pipeline_iterate_where_select_limit() {
        let data = json!([
            {"name": "Alice", "age": 30},
            {"name": "Bob", "age": 25},
            {"name": "Carol", "age": 35},
            {"name": "Dave", "age": 29},
            {"name": "Eve", "age": 40},
            {"name": "Frank", "age": 22}
        ]);
        let result = execute(
            &[
                Step::Iterate,
                Step::Where(Expr::BinOp(
                    Box::new(Expr::Field(vec!["age".into()])),
                    Op::Gt,
                    Box::new(Expr::Literal(json!(28))),
                )),
                Step::Select(vec![("name".into(), Expr::Field(vec!["name".into()]))]),
                Step::Limit(5),
            ],
            data,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                json!({"name": "Alice"}),
                json!({"name": "Carol"}),
                json!({"name": "Dave"}),
                json!({"name": "Eve"}),
            ]
        );
    }
}
