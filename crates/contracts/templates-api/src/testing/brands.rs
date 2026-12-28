// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `templates.brand@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_saved_brand_never_changes() {
//!     brands::saving(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any brand.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};

use crate::{
    AskBrand, AskVoice, Background, Brand, BrandId, BrandValues, Colour, FooterLink, FormOfAddress,
    PictureId, TemplateBrand, Tone, UsualLength, Voice,
};

/// What the suite needs of the thing it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service.
    fn brand(&self) -> Arc<dyn TemplateBrand>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a picture this project may use, and answers its id. The same number is the same picture.
    async fn add_picture(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        number: u64,
    ) -> PictureId;

    /// Saves another state of the kit, as its page does.
    async fn save_brand(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        values: BrandValues,
    ) -> Brand;

    /// Saves how a project speaks. The number is counted there.
    async fn save_voice(&self, workspace: &Workspace, project: ProjectId, voice: Voice) -> Voice;
}

fn colour(text: &str) -> Colour {
    Colour::parse(text).expect("a colour")
}

/// The kit of a boat builder, with every member filled in.
fn full(logos: [PictureId; 2]) -> BrandValues {
    let [logo, logo_dark] = logos;
    BrandValues {
        name: "Acme Boats".to_owned(),
        logo: Some(logo),
        logo_dark: Some(logo_dark),
        main_colour: Some(colour("#0D6DFF")),
        main_colour_dark: Some(colour("#7FB2FF")),
        background: Background::Soft,
        face: Some("serif".to_owned()),
        legal_name: Some("Acme Boats Example Ltd".to_owned()),
        postal_address: Some("1 Harbour Way, Exampletown".to_owned()),
        legal_line: Some("Register number 000000".to_owned()),
        footer_line: Some("Boats that float.".to_owned()),
        footer_links: vec![FooterLink {
            word: "Imprint".to_owned(),
            address: "https://boats.example.com/imprint".to_owned(),
        }],
    }
}

async fn brand_of<B: Bench>(
    bench: &B,
    call: &Call,
    project: ProjectId,
    version: Option<BrandId>,
) -> Option<Brand> {
    let asked = AskBrand { project, version };
    let found = bench.brand().brand(call, asked).await;
    found.expect("an answer")
}

/// Each save is a state of its own that stays readable by its id, and the newest one is the kit.
pub async fn saving(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let boats = bench.add_project(&acme).await;
    let tents = bench.add_project(&acme).await;
    assert_eq!(brand_of(bench, &call, boats, None).await, None);

    let logos = [
        bench.add_picture(&acme, boats, 1).await,
        bench.add_picture(&acme, boats, 2).await,
    ];
    let first = bench.save_brand(&acme, boats, full(logos)).await;
    assert_eq!((first.number, &first.values), (1, &full(logos)));
    let newest = brand_of(bench, &call, boats, None).await;
    assert_eq!(newest.as_ref(), Some(&first), "every member comes back");

    let named = BrandValues::named("Acme".to_owned());
    let second = bench.save_brand(&acme, boats, named).await;
    assert_eq!(second.number, 2);
    assert_ne!(second.id, first.id);
    assert_eq!(brand_of(bench, &call, boats, None).await, Some(second));
    let old = brand_of(bench, &call, boats, Some(first.id)).await;
    assert_eq!(old.as_ref(), Some(&first), "a saved state never changes");

    let unknown = BrandId(CountedIds::nth(0xF_FFFF));
    assert_eq!(brand_of(bench, &call, boats, Some(unknown)).await, None);
    for version in [None, Some(first.id)] {
        let elsewhere = brand_of(bench, &call, tents, version).await;
        assert_eq!(elsewhere, None, "of another project");
        let theirs = brand_of(bench, &call_in(&birch), boats, version).await;
        assert_eq!(theirs, None, "of another workspace");
    }
    let of_tents = BrandValues::named("Acme Tents".to_owned());
    let of_tents = bench.save_brand(&acme, tents, of_tents).await;
    assert_eq!(of_tents.number, 1, "each project counts for itself");
}

/// Each member that changes gives another mark, and the same values give the same one.
pub async fn marking(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let project = bench.add_project(&acme).await;
    let mut pictures = Vec::new();
    for number in 1..=4 {
        pictures.push(bench.add_picture(&acme, project, number).await);
    }
    let base = || full([pictures[0], pictures[1]]);
    let other = [
        BrandValues {
            name: "Acme".to_owned(),
            ..base()
        },
        BrandValues {
            logo: Some(pictures[2]),
            ..base()
        },
        BrandValues {
            logo_dark: Some(pictures[3]),
            ..base()
        },
        BrandValues {
            main_colour: Some(colour("#0D6DFE")),
            ..base()
        },
        BrandValues {
            main_colour_dark: None,
            ..base()
        },
        BrandValues {
            background: Background::White,
            ..base()
        },
        BrandValues {
            face: Some("sans".to_owned()),
            ..base()
        },
        BrandValues {
            legal_name: Some("Acme Example Ltd".to_owned()),
            ..base()
        },
        BrandValues {
            postal_address: Some("2 Harbour Way, Exampletown".to_owned()),
            ..base()
        },
        BrandValues {
            legal_line: None,
            ..base()
        },
        BrandValues {
            footer_line: Some("Boats that float".to_owned()),
            ..base()
        },
        BrandValues {
            footer_links: Vec::new(),
            ..base()
        },
    ];
    let first = bench.save_brand(&acme, project, base()).await.mark;
    let mut marks = BTreeSet::from([first.clone()]);
    for values in other {
        let saved = bench.save_brand(&acme, project, values.clone()).await;
        assert!(marks.insert(saved.mark), "{values:?} has its own mark");
    }
    let again = bench.save_brand(&acme, project, base()).await;
    assert_eq!(again.mark, first, "the same values");
}

/// The voice of a project is the one saved last, with its number.
pub async fn speaking(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let boats = bench.add_project(&acme).await;
    let tents = bench.add_project(&acme).await;
    let ask = async |call: Call, project| {
        let found = bench.brand().voice(&call, AskVoice { project }).await;
        found.expect("an answer")
    };
    assert_eq!(ask(call_in(&acme), boats).await, None);
    let lines = |text: &str| vec![text.to_owned()];
    let voice = Voice {
        number: 0,
        sentence: Some("Like somebody who builds boats.".to_owned()),
        tone: Some(Tone::Plain),
        address: Some(FormOfAddress::Familiar),
        length: Some(UsualLength::Short),
        topics: lines("wood"),
        topics_to_avoid: lines("politics"),
        words_to_avoid: lines("revolutionary"),
        names_to_avoid: lines("Another Boat Builder"),
        sign_off: Some("Your Acme".to_owned()),
        samples: lines("We oil every plank twice."),
    };
    let first = bench.save_voice(&acme, boats, voice.clone()).await;
    assert_eq!(first, Voice { number: 1, ..voice });
    assert_eq!(ask(call_in(&acme), boats).await, Some(first));

    let second = bench.save_voice(&acme, boats, Voice::default()).await;
    assert_eq!(second.number, 2, "each save counts");
    assert_eq!(ask(call_in(&acme), boats).await, Some(second));
    assert_eq!(ask(call_in(&acme), tents).await, None, "another project");
    assert_eq!(ask(call_in(&birch), boats).await, None, "another workspace");
}
