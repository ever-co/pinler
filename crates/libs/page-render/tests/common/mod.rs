// SPDX-License-Identifier: Apache-2.0
//! Eight made-up forms, and what draws them.
#![allow(
    dead_code,
    clippy::expect_used,
    reason = "each test file uses some of it, and stops where something is not as it set it up"
)]

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ever_pinler_form_check::{
    Amount, CountryNames, Fault, Field, FieldId, InLanguages, PageTexts, Sent, Wrong,
};
use ever_pinler_page_render::{
    Filling, Look, OtherLanguage, Page, Part, Picture, Pictures, Search, Shows,
};
use ever_pinler_templates_api::{BrandValues, PictureId};
use serde::Deserialize;
use serde_json::Value as Json;

/// The languages of the made-up forms with their two files.
pub(crate) const LANGUAGES: [(&str, &str, &str); 3] = [
    (
        "en",
        include_str!("../../../../modules/forms/data/page-texts.en.yaml"),
        include_str!("../../../../modules/forms/data/countries.en.yaml"),
    ),
    (
        "de",
        include_str!("../../../../modules/forms/data/page-texts.de.yaml"),
        include_str!("../../../../modules/forms/data/countries.de.yaml"),
    ),
    (
        "ar",
        include_str!("../../../../modules/forms/data/page-texts.ar.yaml"),
        include_str!("../../../../modules/forms/data/countries.ar.yaml"),
    ),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Forms {
    pictures: BTreeMap<PictureId, (String, u32, u32)>,
    pub(crate) forms: Vec<MadeUp>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MadeUp {
    pub(crate) name: String,
    pub(crate) title: InLanguages,
    pub(crate) parts: Vec<Part>,
    pub(crate) fields: Vec<Field>,
    pub(crate) brand: BrandValues,
    #[serde(default)]
    pub(crate) look: Look,
    #[serde(default)]
    pub(crate) button: InLanguages,
    #[serde(default)]
    pub(crate) sent: Option<Vec<(String, String)>>,
    #[serde(default)]
    pub(crate) wrong: Vec<(FieldId, Json)>,
    #[serde(default)]
    pub(crate) notice: Option<String>,
    #[serde(default)]
    pub(crate) privacy: Option<String>,
    #[serde(default)]
    pub(crate) report: Option<String>,
    #[serde(default)]
    pub(crate) search: InLanguages,
    #[serde(default)]
    pub(crate) languages: bool,
}

pub(crate) fn forms() -> Forms {
    serde_json::from_str(include_str!("../forms.json")).expect("the made-up forms")
}

impl Forms {
    pub(crate) fn pictures(&self) -> Pictures {
        let pictures = self.pictures.iter();
        let read = pictures.map(|(id, (address, width, height))| {
            let picture = Picture {
                address: address.clone(),
                width: *width,
                height: *height,
            };
            (*id, picture)
        });
        read.collect()
    }
}

/// The two files of a language, read once for all pages.
pub(crate) fn language(tag: &str) -> &'static (PageTexts, CountryNames) {
    static READ: LazyLock<Vec<(PageTexts, CountryNames)>> = LazyLock::new(|| {
        let read = |(_, texts, countries): &(&str, &str, &str)| {
            let texts = PageTexts::read(texts).expect("the sentences");
            (texts, CountryNames::read(countries).expect("the countries"))
        };
        LANGUAGES.iter().map(read).collect()
    });
    let mut read = LANGUAGES.iter().zip(&*READ);
    let found = read.find(|((one, ..), _)| *one == tag);
    found.expect("one of the three languages").1
}

fn fault(written: &Json) -> Fault {
    let word = written.as_str().unwrap_or_default();
    match word {
        "needed-choice" => Fault::NeededChoice,
        "needed-tick" => Fault::NeededTick,
        "email" => Fault::Email,
        _ => {
            let most = written["high"].as_i64().expect("the highest number");
            Fault::NumberHigh(Amount::whole(most).expect("a number"))
        }
    }
}

/// Draws a form as the page of this language shows it.
pub(crate) fn draw(form: &MadeUp, pictures: &Pictures, tag: &str) -> String {
    let (texts, countries) = language(tag);
    let own = |words: &InLanguages| words.get(&texts.language).cloned();
    let sent = form.sent.clone().map(Sent::form);
    let wrong: Vec<Wrong> = form
        .wrong
        .iter()
        .map(|(field, written)| Wrong {
            field: field.clone(),
            fault: fault(written),
        })
        .collect();
    let (title, button, about) = (own(&form.title), own(&form.button), own(&form.search));
    let languages: Vec<OtherLanguage> = LANGUAGES
        .iter()
        .filter(|_| form.languages)
        .map(|(other, ..)| OtherLanguage {
            language: (*other).to_owned(),
            name: language(other).0.name.clone(),
            address: format!("/f/{}-0123456789?language={other}", form.name),
        })
        .collect();
    let action = format!("/f/{}-0123456789?language={tag}", form.name);
    let notice = form
        .notice
        .as_ref()
        .map(|_| texts.form.press_again.as_str());
    let page = Page {
        texts,
        title: title.as_deref().unwrap_or_default(),
        look: &form.look,
        brand: &form.brand,
        pictures,
        languages: &languages,
        report: form.report.as_deref(),
        search: about.as_deref().map(|description| Search {
            description,
            canonical: "https://pages.example/f/partner-0123456789",
        }),
        nonce: "bm9uY2U",
        script: None,
        shows: Shows::Form {
            parts: &form.parts,
            form: Filling {
                fields: &form.fields,
                countries,
                action: &action,
                token: "v1.7.made-up",
                button: button.as_deref(),
                sent: sent.as_ref(),
                wrong: &wrong,
                notice,
                news_ticked: false,
                company: form.brand.legal_name.as_deref().unwrap_or(&form.brand.name),
                privacy: form.privacy.as_deref(),
            },
        },
    };
    page.draw()
}
