use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "typelua",
    version,
    about = "TypeLua compiler",
    long_about = "TypeLua is a statically typed Lua language that compiles .tlua files to .lua"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Build { input: PathBuf },
}

fn main() -> anyhow::Result<()> {
    install_panic_hook();
    let cli = Cli::parse();
    match cli.command {
        Command::Build { input } => build(input),
    }
}

fn build(input: PathBuf) -> anyhow::Result<()> {
    let source = fs::read_to_string(&input)
        .with_context(|| format!("failed to read input file '{}'", input.display()))?;

    let lua = typelua_compiler::compile(&source).map_err(anyhow::Error::msg)?;

    write_stdout(&lua).context("failed to write output")
}

/// Writes to stdout, treating a closed pipe (e.g. `| head`) as a normal exit.
fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    let result = writeln!(stdout, "{text}").and_then(|()| stdout.flush());

    match result {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("typelua: internal compiler error");
        eprintln!("{info}");
        eprintln!();
        eprintln!("This is a bug in TypeLua. Please report it.");
    }));
}
