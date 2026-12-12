use clap::Parser;

/// AVIary command line: every engine function, for tests and automation.
#[derive(Parser)]
#[command(name = "aviary-cli", version = aviary_core::VERSION)]
struct Cli {}

fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    println!("aviary-cli {}", aviary_core::VERSION);
    Ok(())
}
