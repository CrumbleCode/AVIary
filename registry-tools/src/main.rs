use clap::Parser;

/// Tools for the AVIary registry: validate, build-index, sign, verify, draft, scout, watch.
#[derive(Parser)]
#[command(name = "registry-tools", version = aviary_core::VERSION)]
struct Cli {}

fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    println!("registry-tools {}", aviary_core::VERSION);
    Ok(())
}
