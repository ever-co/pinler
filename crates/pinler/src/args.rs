// SPDX-License-Identifier: Apache-2.0
//! The command line: which commands there are and what they take.

use clap::{Args, Parser, Subcommand};
use clap_complete::Shell;

use crate::base::screen::Format;

/// Pinler from the command line: audits, keywords, rank, mentions, submissions, content and reports.
#[derive(Debug, Parser)]
#[command(
    name = "pinler",
    bin_name = "pinler",
    version,
    propagate_version = true,
    arg_required_else_help = true,
    after_help = "Start with `pinler login`, then `pinler whoami`.\n\
                  Results are tables on a screen and JSON elsewhere. Exit codes: 0 done, 2 wrong use, 3 not signed \
                  in, 4 refused, 5 not found, 6 limit, 7 server or network, 8 the work itself failed."
)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub(crate) globals: Globals,
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// Flags every command takes.
#[derive(Debug, Clone, Default, Args)]
#[expect(clippy::struct_excessive_bools, reason = "each is a flag of its own")]
pub(crate) struct Globals {
    /// The sign-in to use, by its name, or the workspace to name with a key from the environment.
    #[arg(long, global = true, value_name = "NAME", help_heading = "Everywhere")]
    pub(crate) workspace: Option<String>,
    /// The address of the server.
    #[arg(long, global = true, value_name = "URL", help_heading = "Everywhere")]
    pub(crate) server: Option<String>,
    /// Writes one JSON document.
    #[arg(long, global = true, help_heading = "Everywhere")]
    pub(crate) json: bool,
    /// Writes one JSON document per line.
    #[arg(long, global = true, help_heading = "Everywhere")]
    pub(crate) jsonl: bool,
    /// Writes tables also where no screen is.
    #[arg(long, global = true, help_heading = "Everywhere")]
    pub(crate) table: bool,
    /// Writes ids only.
    #[arg(long, short, global = true, help_heading = "Everywhere")]
    pub(crate) quiet: bool,
    /// Agrees to what would be asked first.
    #[arg(long, short, global = true, help_heading = "Everywhere")]
    pub(crate) yes: bool,
}

impl Globals {
    /// The wished form. The last of the list wins when several are given.
    pub(crate) fn format(&self) -> Option<Format> {
        let wishes = [
            (self.table, Format::Table),
            (self.json, Format::Json),
            (self.jsonl, Format::Lines),
            (self.quiet, Format::Quiet),
        ];
        let wishes = wishes.into_iter().rev();
        wishes
            .filter(|(is_set, _)| *is_set)
            .map(|(_, form)| form)
            .next()
    }

    /// Takes the flags of the program out of words that were kept for an operation.
    pub(crate) fn take_from(&mut self, words: Vec<String>) -> Vec<String> {
        let mut left = Vec::new();
        let mut words = words.into_iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--" => {
                    left.push(word);
                    left.extend(words.by_ref());
                }
                "--json" => self.json = true,
                "--jsonl" => self.jsonl = true,
                "--table" => self.table = true,
                "--quiet" | "-q" => self.quiet = true,
                "--yes" | "-y" => self.yes = true,
                "--workspace" => self.workspace = words.next(),
                "--server" => self.server = words.next(),
                _ => match word.split_once('=') {
                    Some(("--workspace", name)) => self.workspace = Some(name.to_owned()),
                    Some(("--server", address)) => self.server = Some(address.to_owned()),
                    _ => left.push(word),
                },
            }
        }
        left
    }
}

/// The commands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Signs in with a key and keeps it.
    Login(Login),
    /// Forgets a sign-in and its key.
    Logout(Logout),
    /// Shows the server, the workspace and the access of your key.
    Whoami,
    /// Lists the sign-ins, or changes to another one.
    Use {
        /// The name of the sign-in to change to.
        name: Option<String>,
    },
    /// Checks a page, or audits its site when it belongs to one of your projects.
    Audit(Audit),
    /// Where a site ranks for keywords.
    Rank(Rank),
    /// Keyword ideas with their volume and difficulty.
    Keywords(Keywords),
    /// Your projects: list, show, add, use.
    Projects(Words),
    /// Research runs: list, show, follow, compare.
    Runs(Words),
    /// Where buyers find you: buyer questions, cited pages, prospects, pitches and their threads.
    Mentions(Words),
    /// Submissions to directories and lists: search, prepare, approve, send, check, the campaign.
    Submit(Words),
    /// Press releases: start, change, approve, export, archive.
    Press(Words),
    /// Content: headlines, briefs, articles, publishing.
    Content(Words),
    /// Whom you never write to: the list, whether somebody is on it, adding somebody.
    DoNotWrite(Words),
    /// Models: every connected one, and which does which kind of work.
    Models(Words),
    /// Reports: the dashboard, actions, audits, usage.
    Report(Words),
    /// Your own search and visit data: performance, opportunities, visits, index checks, sources.
    SiteData(Words),
    /// What answer engines say about your brand: figures, answers, sources, prompts, engines, run now.
    Visibility(Words),
    /// Calls any operation of the API, with help made from its document.
    Api(Api),
    /// Tools and jobs of the toolbox: search, jobs, show, people.
    #[command(subcommand)]
    Tools(Tools),
    /// Runs a tool or a job of the toolbox, with the price first.
    Run(RunTool),
    /// The rest of the toolbox: runs, budget, recipes, own tools, connections, people search.
    Toolbox(Words),
    /// The chat: ask in plain words, and a model does the work with the tools you may use.
    Chat(Words),
    /// The MCP server of Pinler for an agent on this computer, or `mcp install` to add it to one.
    Mcp(Mcp),
    /// Adds the skill of Pinler to an agent.
    Skill {
        #[command(subcommand)]
        install: SkillCommand,
    },
    /// Writes the completion script of a shell.
    Completion {
        /// The shell.
        shell: Shell,
    },
}

/// What `pinler login` takes.
#[derive(Debug, Args)]
#[command(
    after_help = "Where no person can type, set PINLER_API_KEY, or send the key in: `pinler login < key.txt`.\n\
                  A key on the command line would stay in the history of the shell, so it is not taken there."
)]
pub(crate) struct Login {
    /// The name to keep this sign-in under. Without it: the name of the workspace, or the server.
    #[arg(long, value_name = "NAME")]
    pub(crate) name: Option<String>,
    /// Asks for the key. It takes no value.
    #[arg(long, num_args = 0..=1, default_missing_value = "", value_name = "")]
    pub(crate) key: Option<String>,
}

/// What `pinler logout` takes.
#[derive(Debug, Args)]
pub(crate) struct Logout {
    /// The name of the sign-in. Without it: the one in use.
    pub(crate) name: Option<String>,
    /// Forgets every sign-in.
    #[arg(long, conflicts_with = "name")]
    pub(crate) all: bool,
}

/// Where to wait for research, or not.
#[derive(Debug, Clone, Default, Args)]
pub(crate) struct Waiting {
    /// Starts the work and ends; `pinler runs follow ID` waits for it later.
    #[arg(long)]
    pub(crate) no_wait: bool,
    /// The most seconds to wait. Without it: 30 minutes.
    #[arg(long, value_name = "SECONDS", conflicts_with = "no_wait")]
    pub(crate) wait: Option<u64>,
}

/// What research takes.
#[derive(Debug, Args)]
pub(crate) struct Research {
    /// The project, by its name, site or id. Without it: the one you chose.
    #[arg(long, value_name = "PROJECT")]
    pub(crate) project: Option<String>,
    /// The provider to ask. Without it: one that is set up, a free one first.
    #[arg(long, value_name = "ID")]
    pub(crate) provider: Option<String>,
    #[command(flatten)]
    pub(crate) waiting: Waiting,
}

/// What `pinler audit` takes.
#[derive(Debug, Args)]
#[command(
    after_help = "A page of one of your projects is audited with its site, by a run of the server. Any other page, \
                  or every page with --quick, gets the free checks: outline, canonical address and broken links."
)]
pub(crate) struct Audit {
    /// The page, such as https://example.com.
    pub(crate) url: String,
    /// The most pages to read, from 1 to 50.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=50))]
    pub(crate) pages: Option<u8>,
    /// Finds the pages in the sitemaps, not by following links.
    #[arg(long)]
    pub(crate) sitemaps: bool,
    /// Only the free checks of this page.
    #[arg(long)]
    pub(crate) quick: bool,
    /// The project, by its name, site or id. Without it: the one whose site holds the page.
    #[arg(long, value_name = "PROJECT")]
    pub(crate) project: Option<String>,
    /// The provider to ask.
    #[arg(long, value_name = "ID")]
    pub(crate) provider: Option<String>,
    #[command(flatten)]
    pub(crate) waiting: Waiting,
}

/// What `pinler rank` takes.
#[derive(Debug, Args)]
pub(crate) struct Rank {
    /// The keywords, one run each.
    #[arg(required = true)]
    pub(crate) keywords: Vec<String>,
    #[command(flatten)]
    pub(crate) research: Research,
}

/// What `pinler keywords` takes.
#[derive(Debug, Args)]
pub(crate) struct Keywords {
    /// The seed keywords, one run each.
    #[arg(required = true)]
    pub(crate) seeds: Vec<String>,
    /// Only how hard these keywords are, from the free check; no project and no key needed.
    #[arg(long)]
    pub(crate) difficulty: bool,
    /// The market for --difficulty, such as us.
    #[arg(long, requires = "difficulty")]
    pub(crate) market: Option<String>,
    #[command(flatten)]
    pub(crate) research: Research,
}

/// The words behind a group of commands: a verb and what its operation takes.
#[derive(Debug, Args)]
#[command(disable_help_flag = true)]
pub(crate) struct Words {
    /// A verb and its values. Without one: the list of verbs.
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "WORDS"
    )]
    pub(crate) words: Vec<String>,
}

impl Command {
    /// The words a group or `pinler api` keeps for its operation.
    pub(crate) fn words_mut(&mut self) -> Option<&mut Vec<String>> {
        match self {
            Self::Api(api) => Some(&mut api.words),
            Self::Projects(group)
            | Self::Runs(group)
            | Self::Mentions(group)
            | Self::Submit(group)
            | Self::Press(group)
            | Self::Content(group)
            | Self::DoNotWrite(group)
            | Self::Models(group)
            | Self::Report(group)
            | Self::SiteData(group)
            | Self::Visibility(group)
            | Self::Toolbox(group)
            | Self::Chat(group) => Some(&mut group.words),
            Self::Run(run) => Some(&mut run.values),
            _ => None,
        }
    }
}

/// The commands of `pinler tools`.
#[derive(Debug, Subcommand)]
pub(crate) enum Tools {
    /// Finds tools by words.
    Search {
        /// The words.
        words: Vec<String>,
    },
    /// Finds jobs by words: what a person wants done, and the tools that can do it.
    Jobs {
        /// The words.
        words: Vec<String>,
    },
    /// Shows one tool or job: what it takes, an example, its price.
    Show {
        /// The id, such as `search.serp` for a tool or `seo.keywords.find` for a job.
        id: String,
    },
    /// Whether people search is on, who changed it and when; an owner turns it on with its purpose, or off.
    People {
        /// `on` or `off`. Without it: whether it is on.
        #[arg(value_parser = ["on", "off"])]
        switch: Option<String>,
        /// What people search is for, in a sentence. Needed to turn it on.
        #[arg(long, value_name = "SENTENCE", required_if_eq("switch", "on"))]
        purpose: Option<String>,
    },
}

/// What `pinler run` takes.
#[derive(Debug, Args)]
#[command(
    disable_help_flag = true,
    after_help = "Values are given as --name value; --input FILE reads them from a JSON file. --max-price N refuses \
                  a run that would cost more. --no-wait starts it and ends; `pinler tools` shows what there is."
)]
pub(crate) struct RunTool {
    /// The id of a tool, such as `search.serp`, or of a job, such as `seo.keywords.find`.
    pub(crate) id: String,
    /// The values of the run.
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "VALUES"
    )]
    pub(crate) values: Vec<String>,
}

/// What `pinler mcp` takes.
#[derive(Debug, Args)]
#[command(
    after_help = "Without a command it speaks MCP on the standard input and output, with the key of your sign-in, \
                  to the MCP server that belongs to your Pinler server. PINLER_MCP_URL names another one."
)]
pub(crate) struct Mcp {
    #[command(subcommand)]
    pub(crate) command: Option<McpCommand>,
}

/// The commands of `pinler mcp`.
#[derive(Debug, Subcommand)]
pub(crate) enum McpCommand {
    /// Adds Pinler to the MCP servers of an agent. No key is written; the agent uses your sign-in.
    Install(Install),
}

/// The commands of `pinler skill`.
#[derive(Debug, Subcommand)]
pub(crate) enum SkillCommand {
    /// Writes the skill of Pinler where an agent finds it.
    Install(SkillInstall),
}

/// The agents whose settings `pinler` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Agent {
    /// Claude Code: `~/.claude.json`, or `.mcp.json` with --project.
    ClaudeCode,
    /// Codex: `~/.codex/config.toml`.
    Codex,
    /// Cursor: `~/.cursor/mcp.json`, or `.cursor/mcp.json` with --project.
    Cursor,
    /// Any other: the JSON to paste, or the file named with --file.
    Json,
}

/// What `pinler mcp install` takes.
#[derive(Debug, Args)]
pub(crate) struct Install {
    /// The agent.
    pub(crate) agent: Agent,
    /// The settings of the project in the current folder, not those of the person.
    #[arg(long)]
    pub(crate) project: bool,
    /// Another settings file in JSON with `mcpServers`.
    #[arg(long, value_name = "FILE", conflicts_with = "project")]
    pub(crate) file: Option<std::path::PathBuf>,
}

/// What `pinler skill install` takes.
#[derive(Debug, Args)]
pub(crate) struct SkillInstall {
    /// The agent.
    pub(crate) agent: Agent,
    /// The skills of the project in the current folder, not those of the person.
    #[arg(long)]
    pub(crate) project: bool,
}

/// What `pinler api` takes.
#[derive(Debug, Args)]
#[command(
    override_usage = "pinler api list [WORD...]\n       \
                      pinler api <OPERATION> [--help] [--name value ...]\n       \
                      pinler api <METHOD> <PATH> [--name value ...]",
    after_help = "Examples:\n  \
                  pinler api list keyword\n  \
                  pinler api list-projects --all\n  \
                  pinler api get-run --help\n  \
                  pinler api GET /v1/projects"
)]
#[command(disable_help_flag = true)]
pub(crate) struct Api {
    /// `list`, the name of an operation, or a method and a path, then what it takes.
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "WORDS"
    )]
    pub(crate) words: Vec<String>,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    #[test]
    fn the_commands_fit_together() {
        Cli::command().debug_assert();
    }

    #[test]
    fn what_stands_behind_an_operation_is_left_to_it() {
        let words = |typed: &[&str]| match Cli::try_parse_from(typed) {
            Ok(Cli {
                command: Command::Api(api),
                globals,
            }) => (api.words, globals),
            _ => panic!("not read as an operation"),
        };
        let (before, globals) = words(&["pinler", "api", "--json", "get-run", "--help"]);
        assert_eq!(before, ["get-run", "--help"]);
        assert_eq!(globals.format(), Some(Format::Json));
        let (behind, mut globals) =
            words(&["pinler", "api", "get-run", "-h", "--quiet", "--limit", "5"]);
        assert_eq!(globals.format(), None);
        assert_eq!(globals.take_from(behind), ["get-run", "-h", "--limit", "5"]);
        assert_eq!(globals.format(), Some(Format::Quiet));
    }
}
