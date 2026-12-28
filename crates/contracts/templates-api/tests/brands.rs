// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of the brand kits, and the suite notices each fault planted into it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::testing::FakeBrands;
use ever_pinler_templates_api::testing::brands::{self, Bench};
use ever_pinler_templates_api::{
    AskBrand, AskVoice, Brand, BrandValues, PictureId, TemplateBrand, Voice,
};
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    AnswersTheNewestForEveryId,
    ForgetsAMember,
    MixesWorkspaces,
    MarksOnlyTheName,
    CountsForNobody,
    ForgetsTheNamesToAvoid,
}

struct Brands {
    inner: FakeBrands,
    fault: Fault,
}

impl Brands {
    fn call(&self, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }
}

#[async_trait]
impl TemplateBrand for Brands {
    async fn brand(&self, call: &Call, mut asked: AskBrand) -> Answer<Option<Brand>> {
        if self.fault == Fault::AnswersTheNewestForEveryId {
            asked.version = None;
        }
        let mut found = self.inner.brand(&self.call(call), asked).await?;
        if let (Fault::ForgetsAMember, Some(brand)) = (self.fault, &mut found) {
            brand.values.legal_line = None;
        }
        Ok(found)
    }

    async fn voice(&self, call: &Call, asked: AskVoice) -> Answer<Option<Voice>> {
        let mut found = self.inner.voice(&self.call(call), asked).await?;
        if let (Fault::ForgetsTheNamesToAvoid, Some(voice)) = (self.fault, &mut found) {
            voice.names_to_avoid.clear();
        }
        Ok(found)
    }
}

struct FakeBench {
    inner: FakeBrands,
    fault: Fault,
    projects: AtomicU64,
}

#[async_trait]
impl Bench for FakeBench {
    fn brand(&self) -> Arc<dyn TemplateBrand> {
        Arc::new(Brands {
            inner: self.inner.clone(),
            fault: self.fault,
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_picture(&self, _: &Workspace, _: ProjectId, number: u64) -> PictureId {
        PictureId(CountedIds::nth(0x91C_0000 + number))
    }

    async fn save_brand(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        values: BrandValues,
    ) -> Brand {
        let marked_like = BrandValues::named(values.name.clone());
        let mut saved = self.inner.save_brand(workspace.id, project, values);
        if self.fault == Fault::MarksOnlyTheName {
            let other = FakeBrands::default();
            saved.mark = other.save_brand(workspace.id, project, marked_like).mark;
        }
        saved
    }

    async fn save_voice(&self, workspace: &Workspace, project: ProjectId, voice: Voice) -> Voice {
        let mut saved = self.inner.save_voice(workspace.id, project, voice);
        if self.fault == Fault::CountsForNobody {
            saved.number = 1;
        }
        saved
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench {
                    inner: FakeBrands::default(),
                    fault,
                    projects: AtomicU64::new(0),
                };
                let case = tokio::spawn(async move { brands::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(saving, marking, speaking)
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::AnswersTheNewestForEveryId, "saving"),
        (Fault::ForgetsAMember, "saving"),
        (Fault::MixesWorkspaces, "saving"),
        (Fault::MixesWorkspaces, "speaking"),
        (Fault::MarksOnlyTheName, "marking"),
        (Fault::CountsForNobody, "speaking"),
        (Fault::ForgetsTheNamesToAvoid, "speaking"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
