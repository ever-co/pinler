// SPDX-License-Identifier: Apache-2.0
//! What a form may not ask for: 60 labels that are refused and 60 that are not.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_core::language::Language;
use ever_pinler_form_check::{Care, Field, NeverAsk, Reason};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Labels {
    #[serde(rename = "what")]
    _what: String,
    caught: Vec<Caught>,
    free: Vec<Free>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Caught {
    language: Language,
    label: String,
    reason: Reason,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Free {
    language: Language,
    label: String,
}

fn list() -> NeverAsk {
    let file = include_str!("../../../modules/forms/data/never-ask.yaml");
    NeverAsk::read(file).expect("the list")
}

fn language(text: &str) -> Language {
    Language::parse(text).expect("a language")
}

#[test]
fn sixty_labels_are_refused_and_sixty_are_not() {
    let file = include_str!("../../../modules/forms/tests/never-ask.json");
    let labels: Labels = serde_json::from_str(file).expect("labels");
    assert_eq!((labels.caught.len(), labels.free.len()), (60, 60));
    let list = list();
    let missed = labels.caught.iter().filter_map(|one| {
        let found = list.refuses(&one.label, &one.language);
        (found != Some(one.reason)).then(|| format!("{}: {found:?}", one.label))
    });
    let caught = labels.free.iter().filter_map(|one| {
        let found = list.refuses(&one.label, &one.language)?;
        Some(format!("{}: {found:?}", one.label))
    });
    assert_eq!(
        missed.chain(caught).collect::<Vec<_>>(),
        Vec::<String>::new()
    );
}

#[test]
fn every_language_of_the_pages_refuses_the_four_things() {
    let rows = [
        (
            "fr",
            [
                "Votre mot de passe",
                "Code reçu par SMS",
                "Numéro de votre passeport",
                "Numéro de carte bancaire",
            ],
        ),
        (
            "es",
            [
                "Contraseña",
                "Código de verificación",
                "DNI",
                "Número de tarjeta",
            ],
        ),
        (
            "it",
            [
                "La tua password",
                "Codice di verifica",
                "Codice fiscale",
                "Numero della carta",
            ],
        ),
        (
            "nl",
            [
                "Wachtwoord",
                "Pincode",
                "Burgerservicenummer",
                "Kaartnummer",
            ],
        ),
        (
            "pt",
            ["Senha", "Código de acesso", "CPF", "Número do cartão"],
        ),
        (
            "pl",
            [
                "Hasło",
                "Kod dostępu",
                "Numer dowodu osobistego",
                "Numer karty",
            ],
        ),
        (
            "ar",
            ["كلمة المرور", "رمز التحقق", "رقم جواز السفر", "رقم البطاقة"],
        ),
        (
            "he",
            [
                "הסיסמה שלך",
                "קוד אימות",
                "מספר תעודת זהות",
                "מספר כרטיס אשראי",
            ],
        ),
    ];
    let reasons = [
        Reason::Password,
        Reason::AccessCode,
        Reason::IdentityNumber,
        Reason::Card,
    ];
    let list = list();
    for (name, labels) in rows {
        for (label, reason) in labels.into_iter().zip(reasons) {
            assert_eq!(
                list.refuses(label, &language(name)),
                Some(reason),
                "{name}: {label}"
            );
        }
    }
}

#[test]
fn the_label_the_help_and_the_name_in_the_address_are_read() {
    let list = list();
    let refused = |field: serde_json::Value| {
        let field: Field = serde_json::from_value(field).expect("a field");
        list.first_refused(&[field]).map(|(_, reason)| reason)
    };
    let label =
        json!({ "id": "a", "kind": "short-text", "label": { "en": "Word", "de": "Passwort" } });
    assert_eq!(refused(label), Some(Reason::Password));
    let help = json!({ "id": "a", "kind": "short-text", "label": { "en": "Code" }, "help": { "en": "Your PIN" } });
    assert_eq!(refused(help), Some(Reason::AccessCode));
    for name in [
        "password",
        "user_password",
        "card-number",
        "cvv",
        "pin.code",
    ] {
        let hidden = json!({ "id": "a", "kind": "hidden", "value": { "from-address": name } });
        assert!(refused(hidden).is_some(), "{name}");
    }
    let plan = json!({ "id": "a", "kind": "hidden", "value": { "from-address": "plan" } });
    assert_eq!(refused(plan), None);
}

#[test]
fn what_the_law_protects_more_gets_a_note_in_its_own_language() {
    let list = list();
    let rows = [
        ("en", "Allergies", Some(Care::Health)),
        ("en", "Your religion", Some(Care::Belief)),
        ("en", "Health of your website", None),
        (
            "de",
            "Allergien und Unverträglichkeiten",
            Some(Care::Health),
        ),
        ("de", "Gewerkschaftsmitglied", Some(Care::Opinion)),
        ("fr", "Politique de confidentialité", None),
        ("fr", "Origine ethnique", Some(Care::Origin)),
        ("es", "Orientación sexual", Some(Care::PrivateLife)),
        ("it", "Impronte digitali", Some(Care::Body)),
        ("en", "How did you hear about us?", None),
        ("de", "Wie haben Sie von uns gehört?", None),
    ];
    for (name, label, care) in rows {
        assert_eq!(
            list.careful(label, &language(name)),
            care,
            "{name}: {label}"
        );
        assert_eq!(
            list.refuses(label, &language(name)),
            None,
            "{name}: {label}"
        );
    }
}

#[test]
fn a_list_with_a_mistake_is_not_taken() {
    let entry = |word: &str| {
        format!(
            "never:\n  - language: en\n    reason: password\n    words: [\"{word}\"]\nwith_care: []\n"
        )
    };
    assert!(NeverAsk::read(&entry("password")).is_ok());
    assert!(NeverAsk::read(&entry("pass*word")).is_err());
    assert!(NeverAsk::read(&entry("")).is_err());
    assert!(NeverAsk::read("never: []\nwith_care: []\nmore: 1\n").is_err());
}
