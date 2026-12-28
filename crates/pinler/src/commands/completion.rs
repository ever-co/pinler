// SPDX-License-Identifier: Apache-2.0
//! `pinler completion`: the script that lets a shell complete the commands.

use clap::CommandFactory as _;
use clap_complete::{Shell, generate};

use crate::args::Cli;
use crate::base::failure::Outcome;
use crate::base::screen::Screen;

/// Writes the script for a shell.
pub(crate) fn run(screen: &Screen, shell: Shell) -> Outcome {
    let mut script = Vec::new();
    generate(shell, &mut Cli::command(), "pinler", &mut script);
    screen.out(&String::from_utf8_lossy(&script))
}
