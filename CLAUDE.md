# CLAUDE.md

## Project Overview

jx is a modern structured data query tool: **jq, but readable**. Query JSON/YAML/TOML/CSV with English-like syntax, at Rust speed, from a single binary. Designed as both a standalone CLI and an embeddable engine (jx-core crate) for integration with [Claw](https://github.com/user/claw).

## Build & Development Commands

```bash
cargo build              # Build
cargo run -- QUERY        # Run with query
cargo test               # Run all tests
cargo clippy             # Lint
cargo fmt                # Format
cargo fmt -- --check     # Check formatting
```

## Architecture

Three layers, synchronous pipeline:

- **Layer 1 — Input**: Auto-detect and parse JSON/YAML/TOML/CSV/JSONL into `serde_json::Value`
- **Layer 2 — Query Engine**: Lexer → Parser → AST → Lazy iterator executor
- **Layer 3 — Output**: Format as JSON/YAML/CSV/Table with optional coloring

Query execution is a **lazy iterator pipeline** — each step wraps the previous as an iterator adapter. `where .x > 5 | limit(3)` stops scanning after 3 matches.

## Key Dependencies

- `serde` + `serde_json` — core data model
- `clap` (derive) — CLI
- `colored` — terminal output
- `rustyline` — REPL

## Project Structure

- `src/main.rs` — CLI entry point
- `src/input.rs` — Format auto-detection and parsing
- `src/query/lexer.rs` — Tokenizer (jx + jq compat)
- `src/query/parser.rs` — Query AST builder
- `src/query/ast.rs` — Step and Expr types
- `src/query/executor.rs` — Lazy pipeline execution
- `src/output.rs` — Formatting and coloring
- `src/repl.rs` — Interactive mode
- `src/error.rs` — Rich error messages
- `jx-core/` — Library crate for embedding (Claw integration)

## Design Decisions

- **English-like syntax** over jq's terse notation — `where .age > 30` not `select(.age > 30)`
- **Any format** — auto-detect JSON/YAML/TOML/CSV, no separate yq/tomlq/csvq
- **jq compatibility** as a subset — existing jq expressions should work unchanged
- **Lazy evaluation** — iterator pipeline, not materialize-everything
- **Workspace from day one** — jx (CLI) + jx-core (library) for Claw embedding

## Verification Commands

| Gate | Command |
|------|---------|
| typecheck | `cargo check` |
| lint | `cargo clippy` |
| format | `cargo fmt -- --check` |
| tests | `cargo test` |

## Test Conventions

Rust `#[cfg(test)] mod tests` inside each source file. Test names: `{what_it_does}`, e.g. `where_filters_by_number`, `parse_field_access`.

## Philosophy

See `.claude/PHILOSOPHY.md` — jx's engineering philosophy derived from first principles. Core:

- **First Principle**: Structured data is the universal interface; querying it is the developer's most frequent cognitive act
- **Four layers**: every decision must satisfy Practical (speed) + Aesthetic (readable syntax) + Autonomy (single binary, owned forever) + Identity (using jx signals taste)
- **The Algorithm**: Question → Delete → Simplify → Accelerate → Automate — applied to jq's design

## Status

Phase 1 in progress. See `.claude/DESIGN.md` for design, `PLAN.md` for implementation tasks.
