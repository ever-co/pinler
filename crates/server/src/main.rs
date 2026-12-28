// SPDX-License-Identifier: Apache-2.0
//! Starts a server with the settings of its environment, and stops it when the system asks.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ever_pinler_api::compose;
use ever_pinler_core::env::Env;
use ever_pinler_metrics::start_log;
use ever_pinler_server::{
    ChangedSecrets, Config, DataFolder, NotOpened, Roles, check_health, invite, product,
    read_settings_files, set_up, show, start,
};

/// Ends a command that needs a server when there is none.
const NOT_RUNNING: u8 = 10;

/// Ever Pinler: the API, the web app and the agent tools in one program.
#[derive(Debug, Parser)]
#[command(version)]
struct Arguments {
    /// What this server does: a list of api, web, mcp and worker, or all.
    #[arg(long)]
    roles: Option<Roles>,
    #[command(subcommand)]
    command: Option<Command>,
}

/// Without a command the server starts.
#[derive(Debug, Subcommand)]
enum Command {
    /// Opens the app of the server that runs on this computer, signed in as its owner.
    Open {
        /// Writes the address instead of opening it. It works once.
        #[arg(long)]
        no_browser: bool,
        /// Writes the address, the server and how long the address works as JSON. The browser opens as well and uses the
        /// address up, unless `--no-browser` stands beside it.
        #[arg(long)]
        json: bool,
    },
    /// Writes the settings of a new installation, and the key to sign in with. Settings that are there stay as they are.
    Setup {
        /// The folder of the installation.
        #[arg(long, default_value = ".")]
        folder: PathBuf,
        /// The folder the containers of this installation share. They get a copy of the settings there.
        #[arg(long)]
        containers: Option<PathBuf>,
        /// Takes other secrets from the settings than the installation worked with. What was saved with those before
        /// does not open any more, and the database keeps its password until it is changed there too.
        #[arg(long)]
        accept_changed_secrets: bool,
    },
    /// Asks the server with the same settings whether it is well, and ends with 0 when it is. It cannot see what stood on
    /// the command line of the server, so in a container the roles are chosen with PINLER_ROLES.
    Healthcheck,
}

/// What went wrong, and the number the program ends with.
struct Failure {
    sentence: String,
    code: u8,
}

impl<T: std::fmt::Display> From<T> for Failure {
    fn from(error: T) -> Self {
        Self {
            sentence: error.to_string(),
            code: 1,
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let Arguments { roles, command } = Arguments::parse();
    match run(roles, command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure { sentence, code }) => {
            complain(&sentence);
            ExitCode::from(code)
        }
    }
}

async fn run(roles: Option<Roles>, command: Option<Command>) -> Result<(), Failure> {
    // The setup writes the file the others read.
    if !matches!(command, Some(Command::Setup { .. })) {
        read_settings_files()?;
    }
    match command {
        None => serve(roles).await,
        Some(Command::Open { no_browser, json }) => open(no_browser, json).await,
        Some(Command::Setup {
            folder,
            containers,
            accept_changed_secrets,
        }) => {
            let changed = if accept_changed_secrets {
                ChangedSecrets::Accept
            } else {
                ChangedSecrets::Refuse
            };
            setup(&folder, containers.as_deref(), changed)
        }
        Some(Command::Healthcheck) => {
            let config = Config::read(&Env::process(), roles)?;
            Ok(check_health(&config).await?)
        }
    }
}

fn setup(folder: &Path, containers: Option<&Path>, changed: ChangedSecrets) -> Result<(), Failure> {
    for line in set_up(folder, containers, changed)? {
        say(&line);
    }
    Ok(())
}

async fn serve(roles: Option<Roles>) -> Result<(), Failure> {
    let env = Env::process();
    let config = Config::read(&env, roles)?;
    start_log(config.log.format, &config.log.filter)?;
    let parts = product(&config, &env, &compose()).await?;
    let server = start(&config, parts).await?;
    asked_to_stop().await;
    if !server.stop().await {
        tracing::warn!("some requests were still running and were broken off");
    }
    Ok(())
}

async fn open(no_browser: bool, json: bool) -> Result<(), Failure> {
    let folder = DataFolder::find(&Env::process())?;
    let invitation = invite(&folder).await.map_err(|error| Failure {
        code: match error {
            NotOpened::NotRunning | NotOpened::SomebodyElse(_) => NOT_RUNNING,
            NotOpened::Folder(_) => 1,
        },
        sentence: error.to_string(),
    })?;
    if json {
        say(&invitation.to_json());
    } else if no_browser {
        say(invitation.address.reveal());
    }
    if !no_browser {
        show(&invitation.address)?;
    }
    Ok(())
}

#[expect(
    clippy::print_stdout,
    reason = "this is what somebody asked the program for"
)]
fn say(text: &str) {
    println!("{text}");
}

#[expect(
    clippy::print_stderr,
    reason = "the log may not run yet, and whoever starts the program must read this"
)]
fn complain(problem: &str) {
    eprintln!("{problem}");
}

/// Ends when somebody presses Ctrl+C or the system stops the program.
async fn asked_to_stop() {
    let interrupted = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        () = interrupted => {}
        () = terminated() => {}
    }
}

#[cfg(unix)]
async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut signal) => {
            signal.recv().await;
        }
        Err(_) => std::future::pending().await,
    }
}

#[cfg(not(unix))]
async fn terminated() {
    std::future::pending::<()>().await;
}
