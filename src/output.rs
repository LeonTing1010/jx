use colored::Colorize;
use serde_json::Value;

pub struct OutputConfig {
    pub compact: bool,
    pub raw: bool,
    pub color: bool,
}

/// Format a single value for output.
pub fn format_value(value: &Value, config: &OutputConfig) -> String {
    if config.raw {
        // Raw mode: strings without quotes, others as JSON
        match value {
            Value::String(s) => s.clone(),
            _ => serde_json::to_string(value).unwrap_or_default(),
        }
    } else if config.compact {
        serde_json::to_string(value).unwrap_or_default()
    } else {
        let json = serde_json::to_string_pretty(value).unwrap_or_default();
        if config.color {
            colorize_json(&json)
        } else {
            json
        }
    }
}

/// Simple JSON syntax coloring.
///
/// Keys = blue, string values = green, numbers = cyan,
/// bools = yellow, null = red.
fn colorize_json(json: &str) -> String {
    let mut result = String::new();
    let mut chars = json.chars().peekable();
    let mut expecting_key = true;

    while let Some(&ch) = chars.peek() {
        match ch {
            '{' | '[' => {
                result.push(chars.next().unwrap());
                expecting_key = ch == '{';
            }
            '}' | ']' => {
                result.push(chars.next().unwrap());
                expecting_key = false;
            }
            ',' => {
                result.push(chars.next().unwrap());
                // After comma in an object context we expect a key next.
                // We detect object context by scanning ahead for `:` before `{` or `[`.
                // Simple heuristic: set true, will be overridden if we see `[`.
                expecting_key = true;
            }
            ':' => {
                result.push(chars.next().unwrap());
                expecting_key = false;
            }
            '"' => {
                // Collect the full quoted string including quotes
                let s = consume_string(&mut chars);
                if expecting_key {
                    result.push_str(&s.blue().to_string());
                } else {
                    result.push_str(&s.green().to_string());
                }
            }
            _ if ch.is_ascii_digit() || ch == '-' => {
                let s = consume_token(&mut chars);
                result.push_str(&s.cyan().to_string());
            }
            't' | 'f' => {
                let s = consume_token(&mut chars);
                result.push_str(&s.yellow().to_string());
            }
            'n' => {
                let s = consume_token(&mut chars);
                result.push_str(&s.red().to_string());
            }
            _ => {
                // whitespace, newlines, etc. — pass through
                result.push(chars.next().unwrap());
            }
        }
    }
    result
}

/// Consume a JSON quoted string (including the surrounding quotes).
fn consume_string(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    // opening quote
    s.push(chars.next().unwrap());
    loop {
        match chars.next() {
            Some('\\') => {
                s.push('\\');
                if let Some(escaped) = chars.next() {
                    s.push(escaped);
                }
            }
            Some('"') => {
                s.push('"');
                break;
            }
            Some(c) => s.push(c),
            None => break,
        }
    }
    s
}

/// Consume a non-string JSON token (number, bool, null).
fn consume_token(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E' {
            s.push(chars.next().unwrap());
        } else {
            break;
        }
    }
    s
}

/// Print results. Single value prints directly; multiple values print as array.
pub fn print_results(results: &[Value], config: &OutputConfig) {
    if results.is_empty() {
        println!("null");
    } else if results.len() == 1 {
        println!("{}", format_value(&results[0], config));
    } else {
        let arr = Value::Array(results.to_vec());
        println!("{}", format_value(&arr, config));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn no_color() -> OutputConfig {
        OutputConfig {
            compact: false,
            raw: false,
            color: false,
        }
    }

    #[test]
    fn raw_mode_string_without_quotes() {
        let config = OutputConfig {
            raw: true,
            compact: false,
            color: false,
        };
        let val = json!("hello world");
        assert_eq!(format_value(&val, &config), "hello world");
    }

    #[test]
    fn raw_mode_number_as_json() {
        let config = OutputConfig {
            raw: true,
            compact: false,
            color: false,
        };
        let val = json!(42);
        assert_eq!(format_value(&val, &config), "42");
    }

    #[test]
    fn compact_mode_single_line() {
        let config = OutputConfig {
            compact: true,
            raw: false,
            color: false,
        };
        let val = json!({"name": "alice", "age": 30});
        let out = format_value(&val, &config);
        // compact: must be a single line
        assert!(!out.contains('\n'), "compact output should be single line");
        // Must contain the data
        assert!(out.contains("alice"));
        assert!(out.contains("30"));
    }

    #[test]
    fn pretty_mode_indented() {
        let config = no_color();
        let val = json!({"name": "alice"});
        let out = format_value(&val, &config);
        // pretty: must contain newlines and indentation
        assert!(out.contains('\n'), "pretty output should be multi-line");
        assert!(out.contains("  "), "pretty output should be indented");
    }

    #[test]
    fn format_null_value() {
        let config = no_color();
        assert_eq!(format_value(&json!(null), &config), "null");
    }

    #[test]
    fn format_bool_value() {
        let config = no_color();
        assert_eq!(format_value(&json!(true), &config), "true");
        assert_eq!(format_value(&json!(false), &config), "false");
    }

    #[test]
    fn colorize_json_produces_output() {
        // Just verify the colorizer doesn't panic and produces non-empty output
        let input = r#"{"name": "alice", "age": 30, "active": true, "data": null}"#;
        let pretty =
            serde_json::to_string_pretty(&serde_json::from_str::<Value>(input).unwrap()).unwrap();
        let colored = colorize_json(&pretty);
        assert!(!colored.is_empty());
        // Colored output should be at least as long (ANSI codes add length)
        assert!(colored.len() >= pretty.len());
    }
}
