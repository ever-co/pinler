// SPDX-License-Identifier: Apache-2.0
//! The start checks of sign-in against what the old server did with the same settings (`tests/golden/auth/start.json`).
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;

use ever_pinler_auth::settings::{
    AuthSettings, DEMO_ROLES, Installation, StartRefusal, WebSessionKey,
};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_golden_cases::{Cases, GoldenError, check_refusals};
use serde::Deserialize;
use serde_json::{Value, json};

const FILE: &str = "auth/start";
const START: &str = include_str!("../../../tests/golden/auth/start.json");

/// The made-up demo secret of the generator, and the key the old `demoAccessKey` derived from it for `founder`.
const DEMO_SECRET: &str = "made-up-demo-secret-of-the-golden-files-0";
const FOUNDER_KEY: &str = "QJRza3SMDslu0nj9r3tgq9lvGpSCnaVUmmK7aHLp00A";

/// Cases where the new server answers otherwise on purpose (spec 021, US2 and "Found on the way" 1), with the new
/// answer and the old one the file must still hold.
const CHANGED: [(&str, Changed); 3] = [
    (
        "a sign-in address that is no address",
        Changed {
            old: "Invalid URL",
            new: Err("Identity URLs require an HTTPS origin or a local development origin."),
        },
    ),
    (
        "bindings that are no JSON",
        Changed {
            old: "Unexpected token 'a', \"acme\" is not valid JSON",
            new: Err("Invalid browser workspace bindings."),
        },
    ),
    (
        "the public address in place of the sign-in address",
        Changed {
            old: "Set the public Pinler auth origin and a dedicated signing secret of at least 32 characters.",
            new: Ok("https://pinler.example.test/"),
        },
    ),
];

struct Changed {
    old: &'static str,
    /// The sentence now, or the sign-in address the server now starts with.
    new: Result<&'static str, &'static str>,
}

#[derive(Deserialize)]
struct StartCase {
    name: String,
    tags: Vec<String>,
    settings: HashMap<String, String>,
}

impl StartCase {
    /// The settings with the made-up values in place of the marks of the file.
    fn source(&self) -> HashMap<String, String> {
        let real = |value: &String| {
            value
                .replace("<setting:PINLER_DEMO_SECRET>", DEMO_SECRET)
                .replace("<demo-key:founder>", FOUNDER_KEY)
        };
        let settings = self.settings.iter();
        settings
            .map(|(name, value)| (name.clone(), real(value)))
            .collect()
    }

    /// The old server ran in production or in a test; production is the hosted installation now.
    fn installation(&self) -> Installation {
        let production = self
            .settings
            .get("NODE_ENV")
            .is_some_and(|value| value == "production");
        if production {
            return Installation::Hosted;
        }
        Installation::Development
    }

    /// The checks of the web server, which the old one ran apart.
    fn of_the_web(&self) -> bool {
        self.tags.iter().any(|tag| tag == "start 12")
    }
}

/// What the old server made of the settings, in the form of the file.
fn reading(settings: &AuthSettings) -> Value {
    let social: Vec<&str> = settings.methods.social.iter().map(|one| one.id()).collect();
    let operators = settings
        .operator_keys
        .iter()
        .map(|one| one.workspace.as_str());
    let demo = settings
        .demo
        .iter()
        .flat_map(|_| DEMO_ROLES.iter().map(|role| role.workspace.as_str()));
    let workspaces: Vec<&str> = operators.chain(demo).collect();
    json!({
        "methods": {
            "everId": settings.methods.ever_id,
            "emailPassword": settings.methods.email_password,
            "magicLink": settings.methods.magic_link,
            "social": social,
        },
        "operator_workspaces": workspaces,
        "demo": settings.demo.is_some(),
        "proof_bits": settings.visitors.proof_bits,
        "daily_limit": settings.visitors.daily_limit,
    })
}

fn start(case: &StartCase) -> Result<Value, StartRefusal> {
    let source = case.source();
    let installation = case.installation();
    if case.of_the_web() {
        WebSessionKey::read(&source, installation)?;
        return Ok(json!({ "sealed": true }));
    }
    AuthSettings::read(&source, installation).map(|settings| reading(&settings))
}

fn cases_of(text: &str) -> Vec<Value> {
    let file: Value = serde_json::from_str(text).expect("the case file");
    file["cases"].as_array().expect("cases").clone()
}

fn name_of(case: &Value) -> &str {
    case["input"][0]["name"].as_str().expect("a name")
}

fn input_of(case: &Value) -> StartCase {
    serde_json::from_value(case["input"][0].clone()).expect("a start case")
}

#[test]
fn every_start_answers_as_the_old_server_did() -> Result<(), GoldenError> {
    let all = cases_of(START);
    assert_eq!(all.len(), 114);
    let is_changed = |case: &&Value| CHANGED.iter().any(|(name, _)| *name == name_of(case));
    let same: Vec<&Value> = all.iter().filter(|case| !is_changed(case)).collect();
    assert_eq!(same.len(), all.len() - CHANGED.len());
    let text = json!({ "cases": same }).to_string();
    let cases = Cases {
        file: FILE,
        text: &text,
    };
    check_refusals(cases, |(case,): (StartCase,)| {
        start(&case).map_err(|refusal| refusal.sentence)
    })
}

#[test]
fn the_three_cases_that_differ_answer_as_the_spec_decided() {
    let all = cases_of(START);
    for (name, changed) in &CHANGED {
        let case = all
            .iter()
            .find(|case| name_of(case) == *name)
            .expect("the case is in the file");
        assert_eq!(case["error"].as_str(), Some(changed.old), "{name}");
        let answer = AuthSettings::read(&input_of(case).source(), Installation::Development);
        match changed.new {
            Err(sentence) => {
                let refused = answer.err().map(|refusal| refusal.sentence);
                assert_eq!(refused, Some(sentence), "{name}");
            }
            Ok(address) => {
                let settings = answer.expect("it starts");
                assert_eq!(settings.address.map(String::from).as_deref(), Some(address));
            }
        }
    }
}

/// The settings a sentence may stand behind.
fn settings_of(sentence: &str) -> &'static [&'static str] {
    match sentence {
        "Identity URLs require an HTTPS origin or a local development origin." => {
            &["PINLER_AUTH_URL", "PINLER_EVER_ID_ISSUER"]
        }
        "Set the public Pinler auth origin and a dedicated signing secret of at least 32 characters." => {
            &["PINLER_AUTH_URL", "PINLER_AUTH_SECRET"]
        }
        "Invalid browser workspace bindings." | "Invalid browser workspace binding." => {
            &["PINLER_AUTH_WORKSPACE_BINDINGS"]
        }
        "Set PINLER_DEMO_SECRET to a random secret of at least 32 characters." => {
            &["PINLER_DEMO_SECRET"]
        }
        "Set PINLER_DEMO_RESET_HOURS to a whole number of hours from 1 to 720." => {
            &["PINLER_DEMO_RESET_HOURS"]
        }
        "Invalid PINLER_ANONYMOUS_PROOF_BITS." => &["PINLER_ANONYMOUS_PROOF_BITS"],
        "Invalid PINLER_ANONYMOUS_DAILY_LIMIT." => &["PINLER_ANONYMOUS_DAILY_LIMIT"],
        "Set PINLER_WEB_SESSION_SECRET to a random secret of at least 32 characters." => {
            &["PINLER_WEB_SESSION_SECRET"]
        }
        _ => &["PINLER_API_KEYS"],
    }
}

#[test]
fn a_refusal_names_its_setting_and_shows_no_value() {
    for case in cases_of(START).iter().map(input_of) {
        let Err(refusal) = start(&case) else {
            continue;
        };
        let shown = refusal.to_string();
        assert!(
            settings_of(refusal.sentence).contains(&refusal.setting),
            "{}: {shown}",
            case.name
        );
        assert_eq!(shown, format!("{}: {}", refusal.setting, refusal.sentence));
        for value in case.source().values().filter(|value| value.len() >= 8) {
            assert!(!shown.contains(value.as_str()), "{}: {shown}", case.name);
        }
    }
}

fn settings(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    let pairs = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    pairs.collect()
}

const OPERATOR: (&str, &str) = (
    "PINLER_API_KEYS",
    r#"{"acme":"acme-operator-key-made-up-for-tests-000"}"#,
);
const MAIL: [(&str, &str); 3] = [
    OPERATOR,
    ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test:25"),
    ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
];
const SECRET: (&str, &str) = (
    "PINLER_AUTH_SECRET",
    "made-up-signing-secret-of-the-tests-0",
);

#[test]
fn http_on_this_computer_is_refused_only_on_a_hosted_server() {
    let local = settings(&[
        OPERATOR,
        SECRET,
        MAIL[1],
        MAIL[2],
        ("PINLER_AUTH_URL", "http://localhost:3000"),
    ]);
    for installation in [
        Installation::SelfHosted,
        Installation::Desktop,
        Installation::Development,
    ] {
        let settings = AuthSettings::read(&local, installation).expect("it starts");
        let address = settings.address.map(String::from);
        assert_eq!(
            address.as_deref(),
            Some("http://localhost:3000/"),
            "{installation:?}"
        );
    }
    let hosted = AuthSettings::read(&local, Installation::Hosted).expect_err("refused");
    assert_eq!(hosted.setting, "PINLER_AUTH_URL");
}

#[test]
fn the_secret_of_key_sessions_is_needed_on_a_hosted_or_self_hosted_server() {
    let none = settings(&[]);
    for installation in [Installation::Hosted, Installation::SelfHosted] {
        let refused = WebSessionKey::read(&none, installation).expect_err("needed");
        assert_eq!(refused.setting, "PINLER_WEB_SESSION_SECRET");
    }
    for installation in [Installation::Desktop, Installation::Development] {
        assert_eq!(
            WebSessionKey::read(&none, installation),
            Ok(WebSessionKey::Random)
        );
    }
    let short = settings(&[("PINLER_WEB_SESSION_SECRET", "too-short")]);
    assert!(WebSessionKey::read(&short, Installation::Desktop).is_err());
}

#[test]
fn a_public_address_with_a_path_does_not_stand_in_for_the_sign_in_address() {
    let public = ("PINLER_PUBLIC_URL", "https://pinler.example.test/app");
    let refused = AuthSettings::read(
        &settings(&[MAIL[0], MAIL[1], MAIL[2], SECRET, public]),
        Installation::Hosted,
    );
    let refused = refused.expect_err("no sign-in address");
    assert_eq!(refused.setting, "PINLER_AUTH_URL");
    let without_methods = AuthSettings::read(&settings(&[OPERATOR, public]), Installation::Hosted);
    assert!(without_methods.expect("it starts").address.is_none());
}

#[test]
fn the_operator_reads_a_line_about_settings_that_need_a_look() {
    let both = settings(&[
        OPERATOR,
        ("PINLER_AUTH_URL", "https://sign-in.example.test"),
        ("PINLER_PUBLIC_URL", "https://app.example.test"),
        (
            "PINLER_AUTH_RELAY_SECRET",
            "made-up-relay-secret-of-the-tests-000",
        ),
    ]);
    let notes = AuthSettings::read(&both, Installation::Hosted)
        .expect("it starts")
        .notes;
    assert_eq!(notes.len(), 2);
    assert!(notes[0].starts_with("PINLER_AUTH_RELAY_SECRET"));
    assert!(notes[1].starts_with("PINLER_AUTH_URL and PINLER_PUBLIC_URL"));
    let same = settings(&[
        OPERATOR,
        ("PINLER_AUTH_URL", "https://app.example.test"),
        ("PINLER_PUBLIC_URL", "https://app.example.test/"),
    ]);
    let started = AuthSettings::read(&same, Installation::Hosted).expect("it starts");
    assert_eq!(started.notes, Vec::<&str>::new());
}

#[test]
fn the_settings_print_no_secret() {
    let all = settings(&[
        MAIL[0],
        MAIL[1],
        MAIL[2],
        SECRET,
        ("PINLER_AUTH_URL", "https://pinler.example.test"),
        ("PINLER_DEMO", "true"),
        ("PINLER_DEMO_SECRET", DEMO_SECRET),
    ]);
    let settings = AuthSettings::read(&all, Installation::Hosted).expect("it starts");
    let printed = format!("{settings:?}");
    for secret in [
        "acme-operator-key-made-up-for-tests-000",
        SECRET.1,
        DEMO_SECRET,
        FOUNDER_KEY,
    ] {
        assert!(!printed.contains(secret), "{printed}");
    }
    let keys = settings.demo.as_ref().expect("the demo").role_keys();
    let founder = keys
        .into_iter()
        .find(|(role, _)| role.id == "founder")
        .expect("a founder");
    assert_eq!(founder.1.reveal(), FOUNDER_KEY);
}

fn named(settings: &AuthSettings) -> Vec<(String, WorkspaceKind)> {
    let named = settings.named_workspaces().into_iter();
    named
        .map(|one| (one.name.as_str().to_owned(), one.kind))
        .collect()
}

fn expected(pairs: &[(&str, WorkspaceKind)]) -> Vec<(String, WorkspaceKind)> {
    let pairs = pairs.iter().map(|(name, kind)| ((*name).to_owned(), *kind));
    pairs.collect()
}

#[test]
fn the_workspaces_the_settings_name_come_once_each_with_their_kind() {
    let keys = (
        "PINLER_API_KEYS",
        r#"{"acme":"acme-operator-key-made-up-for-tests-000","beta":"beta-operator-key-made-up-for-tests-000"}"#,
    );
    let bindings = (
        "PINLER_AUTH_WORKSPACE_BINDINGS",
        r#"{"person-made-up-0001":"acme","person-made-up-0002":"gamma"}"#,
    );
    let demo = [("PINLER_DEMO", "true"), ("PINLER_DEMO_SECRET", DEMO_SECRET)];
    let operator = WorkspaceKind::Operator;
    let of_operator = [("acme", operator), ("beta", operator), ("gamma", operator)];

    let without_demo = AuthSettings::read(&settings(&[keys, bindings]), Installation::Hosted);
    let without_demo = without_demo.expect("it starts");
    assert_eq!(named(&without_demo), expected(&of_operator));

    let with_demo = settings(&[keys, bindings, demo[0], demo[1]]);
    let first = AuthSettings::read(&with_demo, Installation::Hosted).expect("it starts");
    let roles = DEMO_ROLES
        .iter()
        .map(|role| (role.workspace.as_str(), WorkspaceKind::Demo));
    let all: Vec<(&str, WorkspaceKind)> = of_operator.into_iter().chain(roles).collect();
    assert_eq!(named(&first), expected(&all));

    let again = AuthSettings::read(&with_demo, Installation::Hosted).expect("it starts again");
    assert_eq!(named(&again), named(&first));
}

#[test]
fn the_demo_alone_names_its_three_workspaces() {
    let demo = settings(&[("PINLER_DEMO", "true"), ("PINLER_DEMO_SECRET", DEMO_SECRET)]);
    let started = AuthSettings::read(&demo, Installation::Hosted).expect("it starts");
    let names: Vec<String> = named(&started).into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        names,
        [
            "demo-marketing-lead",
            "demo-agency-strategist",
            "demo-founder"
        ]
    );
}
