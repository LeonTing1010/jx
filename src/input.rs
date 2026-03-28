use serde_json::Value;
use std::io::Read;

/// Read JSON from stdin or a file path.
pub fn read_input(file: Option<&str>) -> Result<Value, String> {
    let text = match file {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?
        }
        None => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("stdin error: {}", e))?;
            buf
        }
    };
    serde_json::from_str(&text).map_err(|e| format!("invalid JSON: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_input_from_file() {
        let dir = std::env::temp_dir().join("jx_test_input");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.json");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(f, r#"{{"name":"alice","age":30}}"#).unwrap();

        let val = read_input(Some(path.to_str().unwrap())).unwrap();
        assert_eq!(val["name"], "alice");
        assert_eq!(val["age"], 30);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn read_input_file_not_found() {
        let result = read_input(Some("/tmp/jx_nonexistent_file_12345.json"));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("cannot read"));
    }

    #[test]
    fn read_input_invalid_json() {
        let dir = std::env::temp_dir().join("jx_test_input");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.json");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(f, "not json at all").unwrap();

        let result = read_input(Some(path.to_str().unwrap()));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("invalid JSON"));

        std::fs::remove_file(&path).ok();
    }
}
