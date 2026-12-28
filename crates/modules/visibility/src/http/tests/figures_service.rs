// SPDX-License-Identifier: Apache-2.0
//! What other modules read of a project is what its pages show, and holds to the contract.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_visibility_api::testing::conformance::{self, Bench};
use ever_pinler_visibility_api::{
    CitedPagesAsked, CitingPagesAsked, FigureFilter, FiguresAsked, PageOwner, Visibility,
};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::VisibilityModule;
use crate::tables::answers::{answer, citation};
use crate::tables::judged::{claim, fact, verdict};
use crate::tables::kinds::MentionState;
use crate::tables::work::opportunity;

pub(super) const REVIEW: &str = "https://reviews.example.com/salon-apps";
pub(super) const IN_GERMAN: &str = "Software für Terminbuchung im Salon";

pub(super) struct ModuleBench(pub(super) Server);

#[async_trait]
impl Bench for ModuleBench {
    fn service(&self) -> Arc<dyn Visibility> {
        self.0.host.service::<dyn Visibility>(&VisibilityModule)
    }

    async fn seed(&self, workspace: &Workspace) -> ProjectId {
        assert_eq!(workspace.id, two_workspaces()[0].id, "whose server it is");
        ProjectId(self.0.project)
    }
}

/// Takes away what the rows of the test project say a model found, so that a test begins before its first call.
async fn nothing_found(txn: &TenantTxn) -> Result<(), DbErr> {
    let conn = txn.conn();
    opportunity::Entity::delete_many().exec(conn).await?;
    claim::Entity::delete_many().exec(conn).await?;
    fact::Entity::delete_many().exec(conn).await?;
    Ok(())
}

/// Ninety days of answers. The brand's site is marked as its own, and the answers that search leave the brand out in the
/// last ten days.
pub(super) async fn bench() -> (ModuleBench, Uuid) {
    let (server, brand) = Server::ninety_days_counted().await;
    let marked = server.mark("acme.test", Some(brand)).await;
    assert_eq!(marked.0, StatusCode::NO_CONTENT);
    let txn = server.txn().await;
    let since = first_day() + Duration::days(DAYS - 10);
    let citing = citation::Entity::find()
        .filter(citation::Column::Url.eq(REVIEW))
        .all(txn.conn())
        .await
        .expect("citations");
    let searching = answer::Entity::find()
        .filter(answer::Column::Id.is_in(citing.iter().map(|one| one.answer_id)))
        .filter(answer::Column::AskedAt.gte(since))
        .all(txn.conn())
        .await
        .expect("answers");
    let left_out = verdict::ActiveModel {
        state: Set(MentionState::NotNamed),
        recommended: Set(false),
        tone: Set(None),
        tone_confidence: Set(None),
        ..Default::default()
    };
    verdict::Entity::update_many()
        .set(left_out)
        .filter(verdict::Column::CompanyId.eq(brand))
        .filter(verdict::Column::AnswerId.is_in(searching.iter().map(|one| one.id)))
        .exec(txn.conn())
        .await
        .expect("left out");
    nothing_found(&txn).await.expect("a clean start");
    txn.commit().await.expect("committed");
    (ModuleBench(server), brand)
}

#[tokio::test]
async fn the_module_offers_its_figures_as_the_contract_says() {
    conformance::service(&bench().await.0).await;
}

#[tokio::test]
async fn the_figures_other_modules_read_are_those_of_the_overview() {
    let (bench, _) = bench().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let first = last - Duration::days(29);
    let asked = FiguresAsked {
        project: ProjectId(bench.0.project),
        filter: FigureFilter::days(first, last),
    };
    let call = call_in(&two_workspaces()[0]);
    let read = bench.service().figures(&call, asked).await;
    let read = read.expect("an answer").expect("figures");
    let path = format!("/overview?from={first}&to={last}");
    let shown = bench.0.send(&bench.0.owner, Method::GET, &path, None).await;
    let shown = &shown.1;
    let own = &shown["companies"][0];
    for (name, figure, times) in [
        ("visibility", read.visibility, 100.0),
        ("shareOfVoice", read.share_of_voice, 100.0),
        ("position", read.position, 1.0),
        ("tone", read.tone, 1.0),
    ] {
        let value = own[name]["value"].as_f64().map(|value| value * times);
        assert_eq!(figure.value, value, "{name} of {shown}");
        let answers = own[name]["answers"].as_u64().unwrap_or_default();
        assert_eq!(figure.answers, answers, "{name} of {shown}");
    }
    assert_eq!(Some(read.planned), shown["period"]["planned"].as_u64());
    assert_eq!(Some(read.answered), shown["period"]["answered"].as_u64());
}

#[tokio::test]
async fn a_page_beside_a_competitor_comes_once_for_a_prompt_with_the_passage_that_names_it() {
    let (bench, _) = bench().await;
    let (service, project) = (bench.service(), ProjectId(bench.0.project));
    let call = call_in(&two_workspaces()[0]);
    let ask = async |competitor| {
        let asked = CitingPagesAsked {
            project,
            competitor,
            days: 30,
        };
        let pages = service.citing_pages(&call, asked).await;
        pages.expect("an answer").expect("pages")
    };
    let pages = ask(None).await;
    let german: Vec<_> = pages.iter().filter(|one| one.prompt == IN_GERMAN).collect();
    assert_eq!(german.len(), 1, "ten answers cite it: {pages:?}");
    let page = german[0];
    assert_eq!(page.url, REVIEW);
    assert_eq!(page.domain, "reviews.example.com");
    assert!(page.passage.contains("Birch Studio"), "{page:?}");
    let rival = bench.0.setup.company;
    assert_eq!(page.competitors, [rival]);
    let last = first_day() + Duration::days(DAYS - 1);
    assert_eq!(page.cited_at.date(), last.date(), "from the newest of them");
    assert_eq!(ask(Some(rival)).await, pages);
    assert_eq!(
        ask(Some(project.0)).await,
        [],
        "no competitor of the project"
    );

    let asked = CitedPagesAsked { project, days: 30 };
    let cited = service.cited_pages(&call, asked).await;
    let cited = cited.expect("an answer").expect("pages");
    assert_eq!(cited.len(), 1, "{cited:?}");
    assert_eq!(cited[0].url, "https://acme.test/");
    assert_eq!(cited[0].owner, PageOwner::Brand);
    assert_eq!((cited[0].citations, cited[0].prompts.len()), (29, 1));
}
