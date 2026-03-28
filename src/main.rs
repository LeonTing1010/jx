mod input;
mod output;
mod query;

use clap::Parser as ClapParser;

#[derive(ClapParser)]
#[command(
    name = "jx",
    about = "jq, but readable — query structured data with English-like syntax"
)]
struct Cli {
    /// Query expression (e.g., '.[] | where .age > 30 | {name}')
    query: String,

    /// Input file (reads from stdin if not provided)
    #[arg(value_name = "FILE")]
    file: Option<String>,

    /// Compact output (single line)
    #[arg(short, long)]
    compact: bool,

    /// Raw output (strings without quotes)
    #[arg(short, long)]
    raw: bool,
}

fn main() {
    let cli = Cli::parse();

    // Read input
    let input = match input::read_input(cli.file.as_deref()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("jx: {}", e);
            std::process::exit(1);
        }
    };

    // Parse query
    let parsed = match query::parser::parse(&cli.query) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("jx: parse error: {}", e);
            std::process::exit(1);
        }
    };

    // Execute
    let results = match query::executor::execute(&parsed.steps, input) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("jx: {}", e);
            std::process::exit(1);
        }
    };

    // Output
    let config = output::OutputConfig {
        compact: cli.compact,
        raw: cli.raw,
        color: std::io::IsTerminal::is_terminal(&std::io::stdout()),
    };
    output::print_results(&results, &config);
}
