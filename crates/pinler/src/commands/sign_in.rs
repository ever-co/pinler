// SPDX-License-Identifier: Apache-2.0
//! Signing in and out, and who is signed in.

use serde_json::{Value, json};
use url::Url;

use crate::args;
use crate::base::answer::{Sender, not_signed_in, refusal};
use crate::base::ask;
use crate::base::client::{Client, Credential, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::{Block, Report, Screen};
use crate::base::settings::{HOSTED, SignIn, name_of};
use crate::base::table::Table;
use crate::session::{Origin, Session, key_from_environment};

/// The header in which the old server names the access of an integration key.
const ACCESS: &str = "x-pinler-integration-scope";
const KEYS_PAGE: &str = "https://app.pinler.com/account/integration-keys";

/// What a key is for.
struct Identity {
    workspace: Option<Value>,
    access: String,
    ends: Option<String>,
}

impl Identity {
    /// Asks the server about the key of `client`.
    fn of(client: &Client) -> Outcome<Self> {
        let checked = client.ask(&Request::get("/v1/providers").query("limit", "1"))?;
        if !checked.is_success() {
            return Err(refusal(&checked, Sender::Key));
        }
        let scope = checked.header(ACCESS).map(str::to_owned);
        // Only the new server says more about a key.
        let me = client.ask(&Request::get("/v1/platform/me"))?;
        let me = if me.is_success() {
            me.json()?
        } else {
            Value::Null
        };
        let scopes = me.get("scopes").and_then(Value::as_array);
        let has_research = scopes.is_some_and(|all| all.iter().any(|one| one == "research"));
        let access = match (scope, scopes) {
            (Some(scope), _) => scope,
            (None, Some(_)) if has_research => "research".to_owned(),
            (None, Some(_)) => "read".to_owned(),
            (None, None) => "everything".to_owned(),
        };
        Ok(Self {
            workspace: me.get("workspace").filter(|one| one.is_object()).cloned(),
            access,
            ends: me
                .get("expiresAt")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    fn workspace_name(&self) -> Option<&str> {
        let name = self.workspace.as_ref()?.get("name")?.as_str()?;
        (!name.trim().is_empty()).then_some(name)
    }

    fn access_words(&self) -> &str {
        match self.access.as_str() {
            "read" => "Read: results are read, nothing is started",
            "research" => "Research: results are read and research is started",
            "everything" => "Everything: the key of the operator",
            other => other,
        }
    }
}

/// `pinler login`.
pub(crate) fn login(session: &mut Session, wanted: &args::Login) -> Outcome {
    if wanted.key.as_ref().is_some_and(|key| !key.is_empty()) {
        return Err(Failure::usage(
            "A key on the command line stays in the history of your shell, so it is not taken there.",
        )
        .next("Run `pinler login` and paste the key when it asks.")
        .next("Where no person can type: `pinler login < key.txt`, or set PINLER_API_KEY.")
        .next("If this was a real key, revoke it and make a new one."));
    }
    let server = session.server_or_hosted()?;
    let key = if let Some(key) = key_from_environment()? {
        key
    } else {
        if Screen::can_ask() {
            session.screen().say(&where_keys_are(&server));
        }
        ask::key()?
    };
    let credential = Credential {
        key: key.clone(),
        workspace: None,
    };
    let client = session.client_for(server.clone(), Some(credential))?;
    let identity = Identity::of(&client)?;
    let name = sign_in_name(session, wanted.name.as_deref(), &identity, &server);
    let before = session.settings.sign_ins.get(&name);
    let project = before
        .filter(|before| before.server == server)
        .and_then(|before| before.project.clone());
    let is_replaced = before.is_some();
    let keeper = session.keys().keep(&name, &key)?;
    session.settings.sign_ins.insert(
        name.clone(),
        SignIn {
            server: server.clone(),
            keeper,
            workspace: None,
            project,
        },
    );
    session.settings.current = Some(name.clone());
    session.save()?;
    let mut report = Report::of(json!({
        "signIn": name,
        "server": server.as_str().trim_end_matches('/'),
        "workspace": identity.workspace,
        "access": identity.access,
        "keyIn": keeper,
    }))
    .id(&name)
    .line(format!(
        "Signed in to {} as `{name}`.",
        server_words(&server)
    ))
    .facts([
        ("Access", identity.access_words().to_owned()),
        ("Key", format!("kept in {}", keeper.words())),
    ]);
    if is_replaced && wanted.name.is_none() {
        report = report.line(format!(
            "This took the place of the earlier `{name}`. To keep two, give them names: `pinler login --name NAME`."
        ));
    }
    let report = report
        .heading("Next")
        .line("pinler audit https://example.com   checks a page")
        .line("pinler projects list               shows your projects");
    session.show(&report)
}

fn where_keys_are(server: &Url) -> String {
    if server.as_str().trim_end_matches('/') == HOSTED {
        return format!("Make a key at {KEYS_PAGE} and paste it here. It is not shown.");
    }
    "Make a key in the web app, under Account, Integration keys, and paste it here. It is not shown."
        .to_owned()
}

fn server_words(server: &Url) -> &str {
    server.as_str().trim_end_matches('/')
}

/// The name a person gave, or the workspace, or the server. A name that belongs to another server stays untouched.
fn sign_in_name(
    session: &Session,
    given: Option<&str>,
    identity: &Identity,
    server: &Url,
) -> String {
    if let Some(given) = given {
        return given.to_owned();
    }
    let host = name_of(server);
    let Some(workspace) = identity.workspace_name() else {
        return host;
    };
    let taken = session.settings.sign_ins.get(workspace);
    if taken.is_some_and(|taken| taken.server != *server) {
        return format!("{workspace} on {host}");
    }
    workspace.to_owned()
}

/// `pinler logout`.
pub(crate) fn logout(session: &mut Session, wanted: &args::Logout) -> Outcome {
    let names: Vec<String> = if wanted.all {
        session.settings.sign_ins.keys().cloned().collect()
    } else {
        let name = wanted.name.clone().or_else(|| session.named_workspace());
        let name = name.or_else(|| session.settings.current.clone());
        let Some(name) = name else {
            return Err(not_signed_in());
        };
        vec![name]
    };
    for name in &names {
        let sign_in = session.settings.sign_ins.get(name);
        let keeper = sign_in.ok_or_else(|| session.no_such_sign_in(name))?.keeper;
        session.keys().forget(name, keeper)?;
        session.settings.sign_ins.remove(name);
        if session.settings.current.as_ref() == Some(name) {
            session.settings.current = None;
        }
        session.save()?;
    }
    let left = session.settings.names();
    let mut report = Report::of(json!({ "signedOut": names }));
    report.ids.clone_from(&names);
    report = match names.as_slice() {
        [] => report.line("No sign-in is kept on this computer."),
        _ => report.line(format!(
            "Signed out: {}. The keys are gone from this computer. They still work until you revoke them in the web app.",
            names.join(", ")
        )),
    };
    if session.settings.current.is_none() && !left.is_empty() {
        report = report.line(format!("Choose another one with `pinler use`: {left}."));
    }
    session.show(&report)
}

/// `pinler whoami`.
pub(crate) fn whoami(session: &Session) -> Outcome {
    let client = session.client()?;
    if !client.has_key() {
        let health = client.document(&Request::get("/health"));
        let server = server_words(client.server()).to_owned();
        health?;
        return Err(not_signed_in()
            .next(format!("The server {server} answers."))
            .with("server", server));
    }
    let identity = Identity::of(client)?;
    let origin = session.origin()?;
    let (name, sign_in) = match &origin {
        Origin::Saved(name, sign_in) => (Some(*name), Some(*sign_in)),
        Origin::Environment | Origin::Nowhere => (None, None),
    };
    let project = sign_in.and_then(|one| one.project.as_ref());
    let server = server_words(client.server());
    let report = Report::of(json!({
        "server": server,
        "signIn": name,
        "workspace": identity.workspace,
        "access": identity.access,
        "expiresAt": identity.ends,
        "keyIn": sign_in.map(|one| one.keeper),
        "project": project,
    }))
    .id(name.unwrap_or(server));
    let kept = sign_in.map_or("the environment".to_owned(), |one| {
        one.keeper.words().to_owned()
    });
    let mut facts = vec![("Server".to_owned(), server.to_owned())];
    let mut fact = |label: &str, value: Option<String>| {
        facts.extend(value.map(|value| (label.to_owned(), value)));
    };
    fact("Sign-in", name.map(str::to_owned));
    fact("Workspace", identity.workspace_name().map(str::to_owned));
    fact("Access", Some(identity.access_words().to_owned()));
    fact("Key ends", identity.ends.clone());
    fact("Key from", Some(kept));
    fact(
        "Project",
        project.map(|one| format!("{} ({})", one.name, one.domain)),
    );
    session.show(&report.block(Block::Facts(facts)))
}

/// `pinler use`.
pub(crate) fn change(session: &mut Session, name: Option<&str>) -> Outcome {
    let Some(name) = name else {
        return list(session);
    };
    let Some(sign_in) = session.settings.sign_ins.get(name) else {
        return Err(session.no_such_sign_in(name));
    };
    let server = server_words(&sign_in.server).to_owned();
    session.settings.current = Some(name.to_owned());
    session.save()?;
    let report = Report::of(json!({ "signIn": name, "server": server }))
        .id(name)
        .line(format!("Commands now use `{name}` on {server}."));
    session.show(&report)
}

fn list(session: &Session) -> Outcome {
    let settings = &session.settings;
    if settings.sign_ins.is_empty() {
        return Err(
            Failure::new(Kind::SignedOut, "No sign-in is kept on this computer.")
                .next("Run `pinler login`."),
        );
    }
    let mut table = Table::new(&["In use", "Name", "Server", "Project"]);
    let mut entries = Vec::new();
    for (name, one) in &settings.sign_ins {
        let is_current = settings.current.as_ref() == Some(name);
        let server = server_words(&one.server);
        let project = one.project.as_ref().map(|project| project.domain.clone());
        table.row([
            if is_current { "yes" } else { "" }.to_owned(),
            name.clone(),
            server.to_owned(),
            project.clone().unwrap_or_default(),
        ]);
        entries.push(json!({
            "name": name,
            "server": server,
            "current": is_current,
            "project": project,
        }));
    }
    let mut report = Report::list(entries).block(Block::Table(table));
    report.ids = settings.sign_ins.keys().cloned().collect();
    session.show(&report)
}
