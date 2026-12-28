// SPDX-License-Identifier: Apache-2.0
//! A judge that rules by cue words, for tests and the demonstration workspace.
//!
//! Its file lists words, each with what it means: a state, a tone, a recommendation. For every company with candidates
//! it reads the candidates in order; the first one that holds a cue decides, by the first cue of the list it holds.
//! Without a cue a company is named, in a plain tone, on its first candidate. It calls nobody. The plugin carries the
//! fake mark, so a hosted server refuses to start with it.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_visibility_judge_api::{
    Candidate, JudgeRequest, JudgeVersion, Judged, JudgedCompany, MentionState, Tone, Verdict,
    VisibilityJudge,
};
use serde::Deserialize;

/// The file of the built-in fake.
pub const CUES: &str = include_str!("../fixtures/cues.json");

/// How sure the fake says it is of a state.
const STATE_CONFIDENCE: f64 = 0.9;

/// How sure it says it is of a tone.
const TONE_CONFIDENCE: f64 = 0.8;

/// A word and what it means.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    /// The word, found in any case.
    pub word: String,
    /// The state it sets; a real mention when it sets none.
    #[serde(default)]
    pub state: Option<MentionState>,
    /// The tone it sets.
    #[serde(default)]
    pub tone: Option<Tone>,
    /// It puts the company forward.
    #[serde(default)]
    pub recommended: bool,
}

/// A whole file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueFile {
    /// The version the verdicts carry.
    pub version: String,
    /// The cues, the strongest first.
    pub cues: Vec<Cue>,
}

/// The judge of one file.
#[derive(Debug, Clone)]
pub struct CueJudge(Arc<CueFile>);

impl CueJudge {
    /// The judge this text describes.
    ///
    /// # Errors
    ///
    /// When it is no file of cues, or names no version.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let file: CueFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if file.version.trim().is_empty() {
            return Err("the file names no version".to_owned());
        }
        Ok(Self(Arc::new(file)))
    }

    /// The built-in judge.
    ///
    /// # Errors
    ///
    /// When the file of this crate is wrong, which its tests show.
    pub fn built_in() -> Result<Self, String> {
        Self::from_file(CUES)
    }

    fn cue_of(&self, candidate: &Candidate) -> Option<&Cue> {
        let text = candidate.text.to_lowercase();
        self.0
            .cues
            .iter()
            .find(|cue| text.contains(&cue.word.to_lowercase()))
    }

    fn verdict(&self, company: &JudgedCompany) -> Option<Verdict> {
        let first = company.candidates.first()?;
        let cued = company
            .candidates
            .iter()
            .find_map(|candidate| self.cue_of(candidate).map(|cue| (candidate, cue)));
        let (candidate, cue) = match cued {
            Some((candidate, cue)) => (candidate, Some(cue)),
            None => (first, None),
        };
        let state = cue.and_then(|cue| cue.state).unwrap_or(MentionState::Named);
        let named = state == MentionState::Named;
        let tone = named.then(|| cue.and_then(|cue| cue.tone).unwrap_or(Tone::Neutral));
        Some(Verdict {
            company: company.id.clone(),
            state,
            recommended: named && cue.is_some_and(|cue| cue.recommended),
            tone,
            state_confidence: STATE_CONFIDENCE,
            tone_confidence: tone.map(|_| TONE_CONFIDENCE),
            passage: candidate.number,
        })
    }
}

#[async_trait]
impl VisibilityJudge for CueJudge {
    async fn judge(&self, _: &Call, request: JudgeRequest) -> Answer<Judged> {
        let verdicts = request
            .companies
            .iter()
            .filter_map(|company| self.verdict(company))
            .collect();
        Ok(Judged {
            verdicts,
            version: self.0.version.clone(),
            by_name_only: false,
            unjudged: Vec::new(),
        })
    }

    async fn version(&self, _: &Call, _: Nothing) -> Answer<JudgeVersion> {
        Ok(JudgeVersion {
            version: self.0.version.clone(),
            by_name_only: false,
        })
    }
}

/// The plugin around a [`CueJudge`].
#[derive(Debug, Clone)]
pub struct JudgeFake(pub CueJudge);

#[async_trait]
impl Plugin for JudgeFake {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.judge.fake"),
            "Made-up judge",
            "Rules by cue words written in a file, for tests and demonstrations.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn VisibilityJudge>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let judge = self.0.clone();
        registrar.provide::<dyn VisibilityJudge>(move |_| Ok(Arc::new(judge.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        let plugin = JudgeFake(CueJudge::built_in().expect("the file of the crate"));
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }

    #[test]
    fn a_file_without_a_version_is_refused() {
        let refused =
            CueJudge::from_file(r#"{ "version": " ", "cues": [] }"#).expect_err("no version");
        assert_eq!(refused, "the file names no version");
    }
}
