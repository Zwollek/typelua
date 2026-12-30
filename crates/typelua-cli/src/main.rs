//! The `typelua` command.

mod line_index;
mod loader;
mod render;

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{ColorChoice, CommandFactory, Parser, Subcommand};
use typelua_compiler::{Compiler, Diagnostic};

use line_index::LineIndex;
use loader::FileLoader;

const EXAMPLES: &str = "\
Examples:
  typelua check src/*.tlua
  typelua build main.tlua
  typelua build main.tlua -o -
  typelua check main.tlua --path lib";

const MAX_ERRORS: usize = 100;

#[derive(Debug, Parser)]
#[command(
    name = "typelua",
    version,
    about = "Compile Typelua to Lua",
    long_about = "Typelua is a statically typed Lua language that compiles .tlua files to .lua",
    after_help = EXAMPLES,
    arg_required_else_help = true
)]
struct Cli {
    /// Color the output
    #[arg(long, value_enum, value_name = "WHEN", default_value_t = ColorChoice::Auto, global = true)]
    color: ColorChoice,

    /// Look for required modules in DIR too
    #[arg(long = "path", value_name = "DIR", global = true)]
    paths: Vec<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check files for errors
    Check {
        /// Files to check, or `-` for stdin
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },

    /// Check files and write Lua next to them
    Build {
        /// Files to build, or `-` for stdin
        #[arg(required = true)]
        files: Vec<PathBuf>,

        /// Write the Lua to FILE, or `-` for stdout
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    install_panic_hook();
    let cli = Cli::parse();
    color_choice(cli.color).write_global();

    let mut session = Session {
        compiler: Compiler::new(Box::new(FileLoader::new(&cli.paths))),
        reported: HashSet::new(),
    };
    let mut ok = true;
    match cli.command {
        Command::Check { files } => {
            for path in &files {
                ok &= session.compile_file(path).is_some();
            }
        }
        Command::Build { files, output } => {
            if output.is_some() && files.len() > 1 {
                Cli::command()
                    .error(
                        ErrorKind::ArgumentConflict,
                        "`--output` takes one input file",
                    )
                    .exit();
            }
            for path in &files {
                ok &= build(&mut session, path, output.as_deref());
            }
        }
    }

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn build(session: &mut Session, path: &Path, output: Option<&Path>) -> bool {
    if loader::is_declaration(path) {
        report(&format!(
            "`{}` is a declaration file, there is nothing to build",
            path.display()
        ));
        return false;
    }
    let Some(lua) = session.compile_file(path) else {
        return false;
    };

    let target = match output {
        Some(output) => output.to_path_buf(),
        None if is_stdin(path) => PathBuf::from("-"),
        None => path.with_extension("lua"),
    };
    if is_stdin(&target) {
        if let Err(error) = write_stdout(&lua) {
            report(&format!("can't write to stdout: {error}"));
            return false;
        }
        return true;
    }
    if same_file(&target, path) {
        report(&format!("`{}` would overwrite its input", path.display()));
        return false;
    }

    match fs::write(&target, &lua) {
        Ok(()) => {
            anstream::eprintln!("wrote {}", target.display());
            true
        }
        Err(error) => {
            report(&format!("can't write `{}`: {error}", target.display()));
            false
        }
    }
}

/// One run of the command.
struct Session {
    compiler: Compiler,
    /// Files whose errors are already printed.
    reported: HashSet<String>,
}

impl Session {
    fn compile_file(&mut self, path: &Path) -> Option<String> {
        let name = if is_stdin(path) {
            "<stdin>".to_owned()
        } else {
            loader::plain(path).display().to_string()
        };
        let source = match read(path) {
            Ok(source) => source,
            Err(error) => {
                report(&format!("can't read `{name}`: {error}"));
                return None;
            }
        };

        let result = self.compiler.compile(&source, &name);
        for file in self.compiler.take_module_errors() {
            self.print(&file.path, &file.source, &file.diagnostics);
        }
        match result {
            Ok(lua) => Some(lua),
            Err(diagnostics) if diagnostics.is_empty() => {
                report(&format!(
                    "could not compile `{name}` (errors in required modules)"
                ));
                None
            }
            Err(diagnostics) => {
                self.print(&name, &source, &diagnostics);
                None
            }
        }
    }

    fn print(&mut self, name: &str, source: &str, diagnostics: &[Diagnostic]) {
        if !self.reported.insert(name.to_owned()) {
            return;
        }
        let index = LineIndex::new(source);
        for d in diagnostics.iter().take(MAX_ERRORS) {
            anstream::eprintln!("{}", render::diagnostic(name, source, &index, d));
        }
        let count = match diagnostics.len() {
            1 => "1 error".to_owned(),
            n if n > MAX_ERRORS => format!("{n} errors, {} not shown", n - MAX_ERRORS),
            n => format!("{n} errors"),
        };
        report(&format!("could not compile `{name}` ({count})"));
    }
}

fn read(path: &Path) -> io::Result<String> {
    if is_stdin(path) {
        let mut source = String::new();
        io::stdin().read_to_string(&mut source)?;
        Ok(source)
    } else {
        fs::read_to_string(path)
    }
}

fn is_stdin(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn report(message: &str) {
    anstream::eprintln!("{}", render::error(message));
}

/// Writes to stdout, treating a closed pipe (e.g. `| head`) as a normal exit.
fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    let result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush());

    match result {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

fn color_choice(choice: ColorChoice) -> anstream::ColorChoice {
    match choice {
        ColorChoice::Auto => anstream::ColorChoice::Auto,
        ColorChoice::Always => anstream::ColorChoice::Always,
        ColorChoice::Never => anstream::ColorChoice::Never,
    }
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("error: internal compiler error: {info}");
        eprintln!("note: this is a bug in Typelua.");
    }));
}

#[cfg(test)]
mod tests;
