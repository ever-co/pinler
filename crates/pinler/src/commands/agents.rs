// SPDX-License-Identifier: Apache-2.0
//! `pinler mcp install` and `pinler skill install`: Pinler in the settings of an agent, without a key in them.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::args::{Agent, Install, SkillInstall};
use crate::base::failure::{Failure, Outcome};
use crate::base::files::{self, Readers};
use crate::base::json_edit::with_member;
use crate::base::screen::{Block, Report};
use crate::session::{Session, variable};

/// The name Pinler has among the MCP servers of an agent.
const NAME: &str = "pinler";
/// The skill as the repository keeps it.
const SKILL: &str = include_str!("../../../../packages/agent-skill/skills/pinler/SKILL.md");
/// The section of Codex for the server.
const CODEX_SECTION: &str = "[mcp_servers.pinler]";

/// `pinler mcp install`.
pub(crate) fn install_mcp(session: &Session, wanted: &Install) -> Outcome {
    let program = program();
    let entry = match wanted.agent {
        Agent::ClaudeCode => json!({ "type": "stdio", "command": program, "args": ["mcp"] }),
        Agent::Codex | Agent::Cursor | Agent::Json => {
            json!({ "command": program, "args": ["mcp"] })
        }
    };
    if wanted.agent == Agent::Json && wanted.file.is_none() {
        let snippet = json!({ "mcpServers": { NAME: entry } });
        return session.show(&Report::of(snippet.clone()).block(Block::Text(pretty(&snippet))));
    }
    let path = settings_file(session, wanted)?;
    let before = read(&path)?;
    let after = if wanted.agent == Agent::Codex {
        codex(&before, &program)
    } else {
        with_member(&before, "mcpServers", NAME, &entry).ok_or_else(|| {
            Failure::local(format!(
                "{} is not a JSON object, so it was left as it is.",
                path.display()
            ))
            .next("Repair it, or give another file with --file.")
        })?
    };
    change(session, &path, &before, &after, "the MCP server of Pinler")
}

/// `pinler skill install`.
pub(crate) fn install_skill(session: &Session, wanted: &SkillInstall) -> Outcome {
    let folder = match (wanted.agent, wanted.project) {
        (Agent::ClaudeCode, false) => session.places.home.join(".claude"),
        (Agent::ClaudeCode, true) => here()?.join(".claude"),
        (Agent::Codex, false) => session.places.home.join(".agents"),
        (Agent::Codex, true) => here()?.join(".agents"),
        (Agent::Cursor, false) => session.places.home.join(".cursor"),
        (Agent::Cursor, true) => here()?.join(".cursor"),
        (Agent::Json, _) => {
            return Err(Failure::usage(
                "A skill is for claude-code, codex or cursor.",
            ));
        }
    };
    let path = folder.join("skills").join(NAME).join("SKILL.md");
    let before = read(&path)?;
    // A checkout on Windows may hold the file with other line ends.
    let skill = SKILL.replace("\r\n", "\n");
    change(session, &path, &before, &skill, "the skill of Pinler")
}

/// Shows what changes, asks, and writes it.
fn change(session: &Session, path: &Path, before: &str, after: &str, what: &str) -> Outcome {
    let place = path.display().to_string();
    let data = json!({ "file": place, "changed": before != after });
    if before == after {
        let report = Report::of(data)
            .id(&place)
            .line(format!("{place} already has {what}."));
        return session.show(&report);
    }
    let verb = if before.is_empty() {
        "Writes"
    } else {
        "Changes"
    };
    session
        .screen()
        .say(&format!("{verb} {place} to add {what}."));
    session.confirm("No key is written there; the agent uses your sign-in.")?;
    files::write(path, after, Readers::Usual)
        .map_err(|error| Failure::local(format!("{place} could not be written: {error}")))?;
    let report = Report::of(data).id(&place).line(format!(
        "{place} now has {what}. Start the agent again to use it."
    ));
    session.show(&report)
}

fn settings_file(session: &Session, wanted: &Install) -> Outcome<PathBuf> {
    if let Some(file) = &wanted.file {
        return Ok(file.clone());
    }
    let home = &session.places.home;
    Ok(match (wanted.agent, wanted.project) {
        (Agent::ClaudeCode, false) => home.join(".claude.json"),
        (Agent::ClaudeCode, true) => here()?.join(".mcp.json"),
        (Agent::Codex, false) => home.join(".codex").join("config.toml"),
        (Agent::Codex, true) => here()?.join(".codex").join("config.toml"),
        (Agent::Cursor, false) => home.join(".cursor").join("mcp.json"),
        (Agent::Cursor, true) => here()?.join(".cursor").join("mcp.json"),
        (Agent::Json, _) => return Err(Failure::usage("Name the file with --file.")),
    })
}

fn here() -> Outcome<PathBuf> {
    std::env::current_dir()
        .map_err(|error| Failure::local(format!("The current folder is not known: {error}")))
}

fn read(path: &Path) -> Outcome<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(Failure::local(format!(
            "{} cannot be read: {error}",
            path.display()
        ))),
    }
}

/// The settings of Codex with the section of Pinler, in place of an earlier one.
fn codex(text: &str, program: &str) -> String {
    let program = Value::from(program).to_string();
    let section = format!("{CODEX_SECTION}\ncommand = {program}\nargs = [\"mcp\"]\n");
    let mut kept: Vec<&str> = Vec::new();
    let mut is_ours = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            is_ours = trimmed == CODEX_SECTION || trimmed.starts_with("[mcp_servers.pinler.");
        }
        if !is_ours {
            kept.push(line);
        }
    }
    let mut kept = kept.join("\n").trim_end().to_owned();
    if !kept.is_empty() {
        kept.push_str("\n\n");
    }
    kept + &section
}

/// The program an agent starts: `pinler` when that is this one on the path, else where this one is.
fn program() -> String {
    let Ok(this) = std::env::current_exe() else {
        return NAME.to_owned();
    };
    let on_path = variable("PATH").and_then(|folders| {
        let file = format!("{NAME}{}", std::env::consts::EXE_SUFFIX);
        let mut found = std::env::split_paths(&folders).map(|folder| folder.join(&file));
        found.find(|path| path.is_file())
    });
    let is_on_path =
        on_path.is_some_and(|path| path.canonicalize().ok() == this.canonicalize().ok());
    if is_on_path {
        return NAME.to_owned();
    }
    // The path as the system names it: a canonical path on Windows starts with `\\?\`, which agents do not read.
    this.display().to_string()
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_of_codex_is_added_once() {
        let text = "model = \"o\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        let once = codex(text, "pinler");
        assert_eq!(
            once,
            "model = \"o\"\n\n[mcp_servers.other]\ncommand = \"x\"\n\n[mcp_servers.pinler]\ncommand = \"pinler\"\nargs = [\"mcp\"]\n"
        );
        let with_more = format!("{once}[mcp_servers.pinler.env]\nA = \"1\"\n\n[profile]\nb = 2\n");
        let twice = codex(&with_more, "C:\\pinler.exe");
        assert_eq!(twice.matches(CODEX_SECTION).count(), 1);
        assert!(twice.contains("command = \"C:\\\\pinler.exe\""), "{twice}");
        assert!(twice.contains("[profile]\nb = 2"), "{twice}");
        assert!(!twice.contains("A = \"1\""), "{twice}");
    }

    #[test]
    fn the_skill_is_the_one_of_the_repository() {
        assert!(
            SKILL
                .replace("\r\n", "\n")
                .starts_with("---\nname: pinler\n")
        );
    }
}
