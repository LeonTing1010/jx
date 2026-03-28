# Plan: jx Phase 1 — Core Query Engine

## Context

jx is a jq replacement with English-like syntax, targeting the "Rust CLI renaissance" wave. Phase 1 delivers the minimum needed for a Show HN post: read JSON from stdin/file, query with the core syntax, output colored JSON. Must feel instantly useful for the #1 use case: `curl ... | jx 'where .status == "active" | {name, email}'`.

## Goal

`echo '[{"name":"Alice","age":30},{"name":"Bob","age":25}]' | jx '.[] | where .age > 28 | {name}'` outputs `[{"name":"Alice"}]` — with colored JSON, from a single binary.

## Verification Conditions (Global)

- [ ] Type layer: `Step`, `Expr`, `Token` enums cover all Phase 1 syntax — compiler enforces exhaustive match
- [ ] Test layer: 50+ tests across lexer/parser/executor — every syntax element has at least one test
- [ ] Gate layer: `cargo check && cargo clippy -- -D warnings && cargo fmt -- --check && cargo test` all pass
- [ ] Integration: `echo '[{"a":1},{"a":2}]' | cargo run -- '.[] | where .a > 1'` prints `{"a":2}`

## Approach

Bottom-up: AST types first (compiler catches everything downstream), then lexer, parser, executor, output, CLI. Each layer is independently testable. No jq compat in Phase 1 — pure jx syntax only. No YAML/TOML/CSV — JSON only. No REPL. Minimal scope for maximum quality.

## Tasks

### Task 1: Define AST types that make illegal states unrepresentable

- Intent: establish the type foundation so the compiler catches invalid queries at compile time
- Verification:
  - `cargo check` passes — all downstream code will pattern-match on these types
  - Test: `ast.rs` round-trip test — construct Step/Expr values, verify Debug output
- Files: `src/query/ast.rs`
- Key types:
  ```rust
  enum Step {
      Identity,              // .
      Field(String),         // .name
      Index(i64),            // .[0]
      Iterate,               // .[]
      Where(Expr),           // where .age > 30
      SortBy(Expr, Order),   // sort_by .age desc
      Limit(usize),          // limit 10
      First(usize),          // first 5
      Select(Vec<(String, Expr)>), // {name, age}
      Reverse,               // reverse
      Flatten,               // flatten
      Count,                 // count
  }

  enum Expr {
      Field(Vec<String>),    // .user.name → ["user", "name"]
      Literal(Value),        // 30, "hello", true, null
      BinOp(Box<Expr>, Op, Box<Expr>),
      Not(Box<Expr>),
      FuncCall(String, Vec<Expr>),
  }

  enum Op { Eq, Ne, Gt, Lt, Ge, Le, Add, Sub, Mul, Div, And, Or }
  enum Order { Asc, Desc }
  ```
- Parallelizable: yes (no file conflicts)

### Task 2: Lexer tokenizes jx query strings

- Intent: turn a query string into a stream of tokens that the parser can consume
- Verification:
  - Test: `lexer.rs` tests — 15+ cases covering: `.name`, `.[0]`, `.[]`, `|`, `where`, `sort_by`, `limit`, `first`, `{`, `}`, string literals, numbers, operators, `and`/`or`/`not`, `asc`/`desc`
  - `cargo test query::lexer` passes
- Files: `src/query/lexer.rs`
- Key design: iterator-based `Lexer` struct, `fn next_token() -> Option<Token>`. Keywords: `where`, `sort_by`, `limit`, `first`, `last`, `reverse`, `flatten`, `count`, `asc`, `desc`, `and`, `or`, `not`, `true`, `false`, `null`.
- Parallelizable: yes (only depends on Token type from Task 1)

### Task 3: Parser builds AST from token stream

- Intent: turn tokens into a validated pipeline of Steps — reject malformed queries with clear errors
- Verification:
  - Test: `parser.rs` tests — 15+ cases:
    - `.` → `[Identity]`
    - `.name` → `[Field("name")]`
    - `.[] | where .age > 30` → `[Iterate, Where(BinOp(Field, Gt, Lit(30)))]`
    - `{name, age}` → `[Select([("name", Field("name")), ("age", Field("age"))])]`
    - `sort_by .age desc | limit 5` → `[SortBy(Field("age"), Desc), Limit(5)]`
    - error on `where` with no expression
    - error on `limit` with no number
  - `cargo test query::parser` passes
- Files: `src/query/parser.rs`
- Depends on: Task 1 (AST types), Task 2 (Lexer)
- Parallelizable: no (needs Task 1 + 2)

### Task 4: Executor evaluates pipeline against JSON data

- Intent: given parsed Steps and a serde_json::Value, produce the query result — this is the engine
- Verification:
  - Test: `executor.rs` tests — 20+ cases:
    - Identity: `.` on `{"a":1}` → `{"a":1}`
    - Field: `.name` on `{"name":"Alice"}` → `"Alice"`
    - Nested: `.user.name` on `{"user":{"name":"Bob"}}` → `"Bob"`
    - Index: `.[1]` on `[10,20,30]` → `20`
    - Iterate: `.[]` on `[1,2,3]` → yields 1, 2, 3
    - Where: `.[] | where .age > 28` on `[{age:30},{age:25}]` → `[{age:30}]`
    - Select: `{name}` on `{"name":"A","age":30}` → `{"name":"A"}`
    - SortBy: `sort_by .age desc` → sorted descending
    - Limit: `limit 2` on 5 items → 2 items
    - First: `first` → single item
    - Count: `count` on 5 items → `5`
    - Pipe: `.[] | where .x > 1 | {x} | limit 2` end-to-end
    - Expr arithmetic: `.price * .quantity`
    - Expr and/or: `where .a > 1 and .b < 10`
    - Expr not: `where not .deleted`
    - Nested field in where: `where .user.role == "admin"`
  - `cargo test query::executor` passes
- Files: `src/query/executor.rs`
- Depends on: Task 1 (AST), Task 3 (Parser — to use `parse()` in integration tests)
- Parallelizable: no (needs Task 1 + 3)

### Task 5: CLI reads input, runs query, outputs colored JSON

- Intent: the user-facing binary — `echo '...' | jx 'query'` or `jx 'query' file.json` works end-to-end
- Verification:
  - Test: integration test in `main.rs` or `tests/` — parse JSON string, run query, check output
  - Manual: `echo '[{"name":"Alice","age":30},{"name":"Bob","age":25}]' | cargo run -- '.[] | where .age > 28 | {name}'` prints `{"name":"Alice"}`
  - `cargo run -- '.' < Cargo.toml` reads stdin (treats as raw text if not JSON — graceful error)
  - `cargo clippy -- -D warnings && cargo fmt -- --check` pass
- Files: `src/main.rs`, `src/input.rs`, `src/output.rs`, `Cargo.toml` (add deps)
- Depends on: Task 4
- Key features:
  - stdin pipe or file arg
  - `--compact` / `-c` flag for compact JSON
  - `--raw` / `-r` flag for unquoted strings
  - colored output when terminal, compact when piped (detect with `atty`)
  - good error messages on parse failure (show position in query)
- Parallelizable: no (final integration)

## Risks

- **Pipe syntax ambiguity**: `|` is used in shell pipes AND jx query pipes. User must quote the query: `jx '.[] | where .x > 1'`. This is the same as jq — not a new problem.
- **Scope creep**: Phase 1 must NOT include YAML/TOML/CSV input, REPL, jq compat, or functions beyond basic ops. These are Phase 2+.

## Final Verification

```bash
cargo check && cargo clippy -- -D warnings && cargo fmt -- --check && cargo test
echo '[{"name":"Alice","age":30},{"name":"Bob","age":25}]' | cargo run -- '.[] | where .age > 28 | {name}'
# Expected: {"name":"Alice"}
```
