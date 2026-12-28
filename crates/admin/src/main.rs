// SPDX-License-Identifier: Apache-2.0
//! Commands for whoever runs or builds Ever Pinler.

use std::error::Error;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ever_pinler_api::{compose, document, published, to_text};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Writes the API document of this build.
    Openapi {
        /// The file to write. Without it the document goes to the standard output.
        #[arg(long)]
        output: Option<PathBuf>,
        /// Leaves out what is not described to the public.
        #[arg(long)]
        published: bool,
    },
}

fn main() -> ExitCode {
    let Command::Openapi { output, published } = Arguments::parse().command;
    match openapi(output, published) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            complain(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn openapi(output: Option<PathBuf>, public: bool) -> Result<(), Box<dyn Error>> {
    let registry = compose();
    let document = document(registry.modules().iter().map(AsRef::as_ref))?;
    let text = if public {
        serde_json::to_string_pretty(&published(&document)?)? + "\n"
    } else {
        to_text(&document)?
    };
    match output {
        Some(file) => std::fs::write(file, text)?,
        None => std::io::stdout().write_all(text.as_bytes())?,
    }
    Ok(())
}

#[expect(clippy::print_stderr, reason = "this is what a command says")]
fn complain(problem: &str) {
    eprintln!("{problem}");
}
