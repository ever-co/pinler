// SPDX-License-Identifier: Apache-2.0
//! One run of the program: the flags, the settings, the screen, and the server it talks to.

use std::cell::{OnceCell, RefCell};

use ever_pinler_core::env::Env;
use ever_pinler_core::secret::Secret;
use serde_json::Value;
use url::Url;

use crate::args::Globals;
use crate::base::answer::not_signed_in;
use crate::base::ask;
use crate::base::client::{Client, Credential, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::keys::Keys;
use crate::base::places::Places;
use crate::base::screen::{Report, Screen};
use crate::base::settings::{HOSTED, SavedProject, Settings, SignIn, server_address};

/// The variables that hold a key. The second is the name other Pinler settings use.
const KEYS: [&str; 2] = ["PINLER_API_KEY", "PINLER_WORKSPACE_KEY"];

/// Everything a command needs.
pub(crate) struct Session {
    /// The flags of the program.
    pub(crate) globals: Globals,
    /// The folders of this person.
    pub(crate) places: Places,
    /// What is remembered.
    pub(crate) settings: Settings,
    screen: RefCell<Screen>,
    client: OnceCell<Client>,
}

/// Where the key in use comes from.
pub(crate) enum Origin<'a> {
    /// A variable of the environment.
    Environment,
    /// A saved sign-in.
    Saved(&'a str, &'a SignIn),
    /// There is none.
    Nowhere,
}

impl Session {
    /// The run with these flags.
    pub(crate) fn open(globals: Globals, screen: Screen) -> Outcome<Self> {
        let places = Places::find()?;
        let settings = Settings::load(&places.config)?;
        Ok(Self {
            globals,
            places,
            settings,
            screen: RefCell::new(screen),
            client: OnceCell::new(),
        })
    }

    /// The screen.
    pub(crate) fn screen(&self) -> Screen {
        self.screen.borrow().clone()
    }

    /// Writes a result.
    pub(crate) fn show(&self, report: &Report) -> Outcome {
        self.screen().show(report)
    }

    /// Asks for a yes, unless `--yes` gave it.
    pub(crate) fn confirm(&self, what: &str) -> Outcome {
        ask::confirm(&self.screen(), what, self.globals.yes)
    }

    /// The kept keys.
    pub(crate) fn keys(&self) -> Keys {
        let may_ask = variable("PINLER_KEYCHAIN").is_none_or(|word| word != "off");
        Keys::beside(&self.places.config, may_ask)
    }

    /// Writes what changed in the settings.
    pub(crate) fn save(&self) -> Outcome {
        self.settings.save(&self.places.config)
    }

    /// The server that was named for this run: by the flag, or by the environment.
    pub(crate) fn named_server(&self) -> Outcome<Option<Url>> {
        let named = self.globals.server.clone();
        let named = named.or_else(|| variable("PINLER_SERVER"));
        named.map(|typed| server_address(&typed)).transpose()
    }

    /// The server when nothing else says which: the named one, or the hosted one.
    pub(crate) fn server_or_hosted(&self) -> Outcome<Url> {
        self.named_server()?
            .map_or_else(|| server_address(HOSTED), Ok)
    }

    /// The sign-in or the workspace that was named for this run.
    pub(crate) fn named_workspace(&self) -> Option<String> {
        let named = self.globals.workspace.clone();
        named.or_else(|| variable("PINLER_WORKSPACE"))
    }

    /// Where the key of this run comes from.
    pub(crate) fn origin(&self) -> Outcome<Origin<'_>> {
        if key_from_environment()?.is_some() {
            return Ok(Origin::Environment);
        }
        if let Some(name) = self.named_workspace() {
            let known = self.settings.sign_ins.get_key_value(&name);
            let (name, sign_in) = known.ok_or_else(|| self.no_such_sign_in(&name))?;
            return Ok(Origin::Saved(name, sign_in));
        }
        let current = self.settings.in_use();
        let Some(server) = self.named_server()? else {
            return Ok(current.map_or(Origin::Nowhere, |(name, one)| Origin::Saved(name, one)));
        };
        // A key never goes to another server than the one it was made for.
        let others = self.settings.sign_ins.iter();
        let others = others.map(|(name, one)| (name.as_str(), one));
        let mut fitting = current.into_iter().chain(others);
        let found = fitting.find(|(_, one)| one.server == server);
        Ok(found.map_or(Origin::Nowhere, |(name, one)| Origin::Saved(name, one)))
    }

    /// The failure for a name that no sign-in has.
    pub(crate) fn no_such_sign_in(&self, name: &str) -> Failure {
        let failure = Failure::new(Kind::Missing, format!("No sign-in is called `{name}`."));
        if self.settings.sign_ins.is_empty() {
            return failure.next("Run `pinler login` to make one.");
        }
        failure.next(format!("There are: {}.", self.settings.names()))
    }

    /// The server, with the key when there is one.
    pub(crate) fn client(&self) -> Outcome<&Client> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = self.connect()?;
        Ok(self.client.get_or_init(|| client))
    }

    /// The server with a key.
    pub(crate) fn signed_in(&self) -> Outcome<&Client> {
        let client = self.client()?;
        client.needs_key()?;
        Ok(client)
    }

    fn connect(&self) -> Outcome<Client> {
        match self.origin()? {
            Origin::Environment => {
                let key = key_from_environment()?.ok_or_else(not_signed_in)?;
                let workspace = self.named_workspace();
                self.client_for(
                    self.server_or_hosted()?,
                    Some(Credential { key, workspace }),
                )
            }
            Origin::Saved(name, sign_in) => {
                let key = self.keys().read(name, sign_in.keeper)?;
                let key = key.ok_or_else(|| {
                    Failure::new(Kind::SignedOut, format!("The key of `{name}` is gone."))
                        .next("Run `pinler login` again.")
                })?;
                let workspace = sign_in.workspace.clone();
                let credential = Credential { key, workspace };
                self.client_for(sign_in.server.clone(), Some(credential))
            }
            Origin::Nowhere => self.client_for(self.server_or_hosted()?, None),
        }
    }

    /// A client that keeps its key off the screen.
    pub(crate) fn client_for(
        &self,
        server: Url,
        credential: Option<Credential>,
    ) -> Outcome<Client> {
        if let Some(credential) = &credential {
            self.screen.borrow_mut().hide(credential.key.reveal());
        }
        let open_line = variable("PINLER_ALLOW_HTTP").is_some_and(|word| word == "true");
        Client::new(server, credential, open_line)
    }

    /// The project a command works in: the named one, or the chosen one.
    pub(crate) fn project(&self, named: Option<&str>) -> Outcome<SavedProject> {
        let client = self.signed_in()?;
        let named = named.map(str::to_owned);
        if let Some(named) = named.or_else(|| variable("PINLER_PROJECT")) {
            return find_project(client, &named);
        }
        if let Origin::Saved(_, sign_in) = self.origin()?
            && let Some(project) = &sign_in.project
        {
            return Ok(project.clone());
        }
        let projects = projects(client)?;
        match projects.as_slice() {
            [only] => Ok(only.clone()),
            [] => Err(Failure::new(Kind::Missing, "There is no project yet.")
                .next("Make one with `pinler projects add https://example.com`.")),
            _ => Err(Failure::usage("Which project is meant is not clear.")
                .next("Name it with `--project`, or choose one with `pinler projects use`.")
                .next(format!("There are: {}.", domains(&projects)))),
        }
    }
}

/// A variable that is set and not empty.
pub(crate) fn variable(name: &str) -> Option<String> {
    Env::process().optional(name).ok().flatten()
}

/// The key from the environment.
pub(crate) fn key_from_environment() -> Outcome<Option<Secret>> {
    let given = KEYS.iter().find_map(|name| Some((name, variable(name)?)));
    let Some((name, text)) = given else {
        return Ok(None);
    };
    ask::checked_key(&text).map(Some).map_err(|_| {
        Failure::new(
            Kind::SignedOut,
            format!("{name} does not hold a key of Pinler."),
        )
        .next("Set it to the whole key, or remove it and run `pinler login`.")
    })
}

/// The projects the key sees.
pub(crate) fn projects(client: &Client) -> Outcome<Vec<SavedProject>> {
    let answer = client.document(&Request::get("/v1/projects").query("limit", "200"))?;
    let listed = entries(&answer).iter().filter_map(project_in);
    Ok(listed.collect())
}

/// The members of a project that are remembered.
pub(crate) fn project_in(value: &Value) -> Option<SavedProject> {
    let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(SavedProject {
        id: text("id")?,
        name: text("name").unwrap_or_default(),
        domain: text("domain").unwrap_or_default(),
    })
}

/// The one list in an answer: the answer itself, or the only member that is a list.
pub(crate) fn entries(answer: &Value) -> &[Value] {
    if let Some(entries) = answer.as_array() {
        return entries;
    }
    let members = answer.as_object().into_iter().flatten();
    let mut lists = members.filter_map(|(_, member)| member.as_array());
    match (lists.next(), lists.next()) {
        (Some(only), None) => only,
        _ => &[],
    }
}

fn find_project(client: &Client, named: &str) -> Outcome<SavedProject> {
    let projects = projects(client)?;
    let site = named
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let is_meant = |one: &&SavedProject| {
        one.id == named
            || one.name.eq_ignore_ascii_case(named)
            || one.domain.eq_ignore_ascii_case(site)
    };
    let mut found = projects.iter().filter(is_meant);
    match (found.next(), found.next()) {
        (Some(only), None) => Ok(only.clone()),
        (None, _) if projects.is_empty() => {
            Err(Failure::new(Kind::Missing, "There is no project yet.")
                .next("Make one with `pinler projects add https://example.com`."))
        }
        (None, _) => {
            let what = format!("No project is called `{named}`.");
            Err(Failure::new(Kind::Missing, what)
                .next(format!("There are: {}.", domains(&projects))))
        }
        _ => Err(
            Failure::usage(format!("More than one project fits `{named}`."))
                .next("Name it by its id: `pinler projects list` shows them."),
        ),
    }
}

/// The sites of projects, for a sentence.
fn domains(projects: &[SavedProject]) -> String {
    const MOST: usize = 10;
    let names = projects.iter().take(MOST).map(|one| one.domain.as_str());
    let mut text = names.collect::<Vec<_>>().join(", ");
    if projects.len() > MOST {
        text.push_str(", ...");
    }
    text
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_list_of_an_answer_is_found_in_both_forms() {
        assert_eq!(entries(&json!([1, 2])).len(), 2);
        assert_eq!(entries(&json!({ "items": [1], "total": 9 })).len(), 1);
        assert_eq!(entries(&json!({ "a": [1], "b": [2] })).len(), 0);
        assert_eq!(entries(&json!("text")).len(), 0);
    }
}
