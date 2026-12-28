// SPDX-License-Identifier: Apache-2.0
//! The brand kits in memory.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;

use crate::{AskBrand, AskVoice, Brand, BrandId, BrandValues, TemplateBrand, Voice};

/// A project of a workspace.
type Place = (WorkspaceId, ProjectId);

#[derive(Debug, Default)]
struct State {
    /// In the order they were saved.
    brands: Vec<(Place, Brand)>,
    voices: Vec<(Place, Voice)>,
}

/// The kits without a database. A copy shares the same kits.
#[derive(Debug, Clone, Default)]
pub struct FakeBrands {
    state: Arc<Mutex<State>>,
}

impl FakeBrands {
    /// Saves another state of the kit.
    pub fn save_brand(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        values: BrandValues,
    ) -> Brand {
        let place = (workspace, project);
        let mut state = self.state();
        let id = BrandId(CountedIds::nth(0xB4A_0000 + state.brands.len() as u64));
        let before = state.brands.iter().filter(|(owner, _)| *owner == place);
        let number = u32::try_from(before.count()).expect("a small number") + 1;
        let brand = Brand {
            id,
            number,
            mark: mark_of(&values),
            values,
        };
        state.brands.push((place, brand.clone()));
        brand
    }

    /// Saves how a project speaks. Its number is counted here.
    pub fn save_voice(&self, workspace: WorkspaceId, project: ProjectId, voice: Voice) -> Voice {
        let place = (workspace, project);
        let mut state = self.state();
        let known = state.voices.iter().find(|(owner, _)| *owner == place);
        let before = known.map_or(0, |(_, voice)| voice.number);
        let voice = Voice {
            number: before + 1,
            ..voice
        };
        state.voices.retain(|(owner, _)| *owner != place);
        state.voices.push((place, voice.clone()));
        voice
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A stand-in for the real mark, which only a library can make. It is another one for other values.
fn mark_of(values: &BrandValues) -> Fingerprint {
    let mut hasher = DefaultHasher::new();
    values.hash(&mut hasher);
    let digits = format!("{:016x}", hasher.finish());
    Fingerprint::parse(digits.repeat(4)).expect("64 digits")
}

#[async_trait]
impl TemplateBrand for FakeBrands {
    async fn brand(&self, call: &Call, asked: AskBrand) -> Answer<Option<Brand>> {
        let place = (call.scope()?.workspace(), asked.project);
        let state = self.state();
        let mut own = state
            .brands
            .iter()
            .rev()
            .filter(|(owner, _)| *owner == place);
        let found = match asked.version {
            Some(id) => own.find(|(_, brand)| brand.id == id),
            None => own.next(),
        };
        Ok(found.map(|(_, brand)| brand.clone()))
    }

    async fn voice(&self, call: &Call, asked: AskVoice) -> Answer<Option<Voice>> {
        let place = (call.scope()?.workspace(), asked.project);
        let state = self.state();
        let found = state.voices.iter().find(|(owner, _)| *owner == place);
        Ok(found.map(|(_, voice)| voice.clone()))
    }
}
