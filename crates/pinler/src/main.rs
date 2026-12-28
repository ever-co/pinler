// SPDX-License-Identifier: Apache-2.0
//! `pinler`: Pinler from the command line. It speaks the public API of a Pinler server, for people, programs and agents.

mod args;
mod base;
mod commands;
mod document;
mod session;

use std::process::ExitCode;

use clap::Parser as _;
use clap::error::{ContextKind, ErrorKind};

use args::{Cli, Command, Mcp, McpCommand, SkillCommand};
use base::failure::{Failure, Outcome};
use base::screen::{Format, Screen};
use commands::{
    agents, api, completion, mcp, projects, research, runs, sign_in, toolbox, verbs, visibility,
};
use session::Session;

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return not_parsed(&error),
    };
    let Cli {
        mut globals,
        mut command,
    } = cli;
    if let Some(words) = command.words_mut() {
        *words = globals.take_from(std::mem::take(words));
    }
    let screen = Screen::new(globals.format());
    if let Command::Completion { shell } = &command {
        return ended(&screen, completion::run(&screen, *shell));
    }
    match Session::open(globals, screen.clone()) {
        Ok(mut session) => {
            let outcome = run(&mut session, &command);
            ended(&session.screen(), outcome)
        }
        Err(failure) => ended(&screen, Err(failure)),
    }
}

fn ended(screen: &Screen, outcome: Outcome) -> ExitCode {
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            screen.failure(&failure);
            ExitCode::from(failure.kind.exit_code())
        }
    }
}

fn run(session: &mut Session, command: &Command) -> Outcome {
    match command {
        Command::Login(wanted) => sign_in::login(session, wanted),
        Command::Logout(wanted) => sign_in::logout(session, wanted),
        Command::Whoami => sign_in::whoami(session),
        Command::Use { name } => sign_in::change(session, name.as_deref()),
        Command::Audit(wanted) => research::audit(session, wanted),
        Command::Rank(wanted) => research::rank(session, wanted),
        Command::Keywords(wanted) => research::keywords(session, wanted),
        Command::Projects(group) => projects::run(session, &group.words),
        Command::Runs(group) => runs::command(session, &group.words),
        Command::Mentions(group) => verbs::run(session, "mentions", verbs::MENTIONS, &group.words),
        Command::Submit(group) => verbs::run(session, "submit", verbs::SUBMIT, &group.words),
        Command::Press(group) => verbs::run(session, "press", verbs::PRESS, &group.words),
        Command::Content(group) => verbs::run(session, "content", verbs::CONTENT, &group.words),
        Command::DoNotWrite(group) => {
            verbs::run(session, "do-not-write", verbs::DO_NOT_WRITE, &group.words)
        }
        Command::Models(group) => verbs::run(session, "models", verbs::MODELS, &group.words),
        Command::Report(group) => verbs::run(session, "report", verbs::REPORT, &group.words),
        Command::SiteData(group) => {
            verbs::run(session, "site-data", verbs::SITE_DATA, &group.words)
        }
        Command::Visibility(group) => visibility::run(session, &group.words),
        Command::Api(wanted) => api::run(session, wanted),
        Command::Tools(wanted) => toolbox::tools(session, wanted),
        Command::Run(wanted) => toolbox::run(session, wanted),
        Command::Toolbox(group) => verbs::run(session, "toolbox", verbs::TOOLBOX, &group.words),
        Command::Chat(group) => verbs::run(session, "chat", verbs::CHAT, &group.words),
        Command::Mcp(Mcp { command: None }) => mcp::run(session),
        Command::Mcp(Mcp {
            command: Some(McpCommand::Install(wanted)),
        }) => agents::install_mcp(session, wanted),
        Command::Skill {
            install: SkillCommand::Install(wanted),
        } => agents::install_skill(session, wanted),
        Command::Completion { .. } => Ok(()),
    }
}

/// Help and the version are results; everything else is a wrong use.
fn not_parsed(error: &clap::Error) -> ExitCode {
    let is_asked = matches!(
        error.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    );
    let typed: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| typed.iter().any(|word| word == flag);
    let wish = match (has("--json"), has("--jsonl")) {
        (_, true) => Some(Format::Lines),
        (true, false) => Some(Format::Json),
        (false, false) => None,
    };
    let screen = Screen::new(wish);
    if is_asked {
        return ended(&screen, screen.out(&error.render().ansi().to_string()));
    }
    if error.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand {
        screen.say(&error.render().to_string());
        return ExitCode::from(base::failure::Kind::Usage.exit_code());
    }
    let is_login = typed.iter().any(|word| word == "login");
    ended(&screen, Err(wrong_use(error, is_login)))
}

fn wrong_use(error: &clap::Error, is_login: bool) -> Failure {
    if is_login && error.kind() == ErrorKind::UnknownArgument {
        // The word may be a key, so it is not repeated.
        return Failure::usage(
            "`pinler login` does not take that. A key is never given on the command line.",
        )
        .next("Run `pinler login` and paste the key when it asks.")
        .next("`pinler login --help` shows what it takes.");
    }
    let text = error.render().to_string();
    let mut parts = text.split("\n\n").map(str::trim);
    let what = parts.next().unwrap_or_default();
    let what = what.trim_start_matches("error: ");
    let mut failure = Failure::usage(base::table::one_line(what));
    for part in parts.filter(|part| !part.is_empty()) {
        failure = failure.next(part);
    }
    if error.get(ContextKind::Usage).is_none() {
        failure = failure.next("`pinler --help` shows every command.");
    }
    failure
}
