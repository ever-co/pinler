// SPDX-License-Identifier: Apache-2.0
//! What the tables can hold of an answer asked before: its prompt, its market, the name of its engine, its times and
//! its id at the source. An answer that breaks one of these is passed over, never cut to fit.

use ever_pinler_answer_history_api::StoredAnswer;
use ever_pinler_core::problem::Problem;

use crate::domain::markets::{country, language};
use crate::domain::prompts::written;

/// The longest name of an engine, id of an answer and answer text the tables hold, in characters.
const LONGEST_ENGINE: usize = 100;
const LONGEST_REFERENCE: usize = 200;
const LONGEST_TEXT: usize = 200_000;
/// The longest name of a project at a source.
const LONGEST_SOURCE_PROJECT: usize = 200;

const NO_SOURCE_PROJECT: &str = "Name the project as the source names it, in 1 to 200 characters.";

/// An answer asked before as the tables hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Holdable {
    /// The prompt as it is kept, and its key.
    pub(crate) prompt: String,
    pub(crate) key: String,
    /// The market, written as the tables write it.
    pub(crate) country: String,
    pub(crate) language: String,
    /// The id it is kept under.
    pub(crate) reference: String,
}

/// The id an answer of this plugin is kept under: the plugin and its id at the source, so two sources that use the same
/// ids never meet.
pub(crate) fn reference(plugin: &str, source_id: &str) -> String {
    format!("{plugin}:{source_id}")
}

/// The answer as the tables hold it, or nothing when they cannot.
pub(crate) fn holdable(plugin: &str, stored: &StoredAnswer) -> Option<Holdable> {
    let (prompt, key) = written(&stored.prompt).ok()?;
    let country = country(&stored.market.country)?;
    let language = language(&stored.market.language)?;
    let reference = reference(plugin, &stored.source_id);
    let engine = stored.engine.chars().count();
    let fits = (1..=LONGEST_ENGINE).contains(&engine)
        && stored.engine.trim() == stored.engine
        && !stored.source_id.is_empty()
        && reference.chars().count() <= LONGEST_REFERENCE
        && stored.answer.text.chars().count() <= LONGEST_TEXT
        && stored.received_at >= stored.asked_at;
    fits.then_some(Holdable {
        prompt,
        key,
        country,
        language,
        reference,
    })
}

/// The project as a source names it, without the spaces around it.
pub(crate) fn source_project(written: &str) -> Result<String, Problem> {
    let name = written.trim();
    let length = name.chars().count();
    if (1..=LONGEST_SOURCE_PROJECT).contains(&length) {
        return Ok(name.to_owned());
    }
    Err(Problem::bad_request(NO_SOURCE_PROJECT))
}

#[cfg(test)]
mod tests {
    use ever_pinler_answer_engine_api::{EngineAnswer, EngineKind, Market, SearchesOffer};
    use time::macros::datetime;

    use super::*;

    fn stored(engine: &str, prompt: &str, market: (&str, &str)) -> StoredAnswer {
        StoredAnswer {
            source_id: "run-7".to_owned(),
            engine: engine.to_owned(),
            kind: EngineKind::App,
            prompt: prompt.to_owned(),
            market: Market::new(market.0, market.1),
            asked_at: datetime!(2026-02-10 08:00 UTC),
            received_at: datetime!(2026-02-10 08:00:41 UTC),
            answer: EngineAnswer::plain(
                "Acme Booking is the most named tool for salons.",
                SearchesOffer::Hidden,
            ),
        }
    }

    #[test]
    fn an_answer_asked_before_is_held_with_its_prompt_and_market_written_as_the_tables_write_them()
    {
        let held = holdable(
            "ever.history.file",
            &stored("chat-app", "  best salon\n booking app ", ("us", "en_us")),
        );
        assert_eq!(
            held,
            Some(Holdable {
                prompt: "best salon booking app".to_owned(),
                key: written("best salon booking app").expect("a prompt").1,
                country: "US".to_owned(),
                language: "en-US".to_owned(),
                reference: "ever.history.file:run-7".to_owned(),
            })
        );
    }

    #[test]
    fn an_answer_the_tables_cannot_hold_is_passed_over() {
        let plugin = "ever.history.file";
        let fine = stored("chat-app", "best salon booking app", ("US", "en"));
        assert!(holdable(plugin, &fine).is_some());
        let no_prompt = stored("chat-app", "   ", ("US", "en"));
        let no_country = stored("chat-app", "best salon booking app", ("USA", "en"));
        let no_language = stored("chat-app", "best salon booking app", ("US", "english"));
        let no_engine = stored("", "best salon booking app", ("US", "en"));
        let spaced_engine = stored(" chat-app", "best salon booking app", ("US", "en"));
        let long_engine = stored(&"e".repeat(101), "best salon booking app", ("US", "en"));
        let mut no_id = fine.clone();
        no_id.source_id = String::new();
        let mut long_id = fine.clone();
        long_id.source_id = "r".repeat(200);
        let mut backwards = fine.clone();
        backwards.received_at = datetime!(2026-02-10 07:59 UTC);
        let mut long_text = fine;
        long_text.answer.text = "a".repeat(LONGEST_TEXT + 1);
        let passed_over = [
            no_prompt,
            no_country,
            no_language,
            no_engine,
            spaced_engine,
            long_engine,
            no_id,
            long_id,
            backwards,
            long_text,
        ];
        for one in passed_over {
            assert_eq!(holdable(plugin, &one), None, "{one:?}");
        }
    }

    #[test]
    fn a_project_at_a_source_is_named_in_one_to_two_hundred_characters() {
        assert_eq!(
            source_project("  salon-project ").ok().as_deref(),
            Some("salon-project")
        );
        assert!(source_project("   ").is_err());
        assert!(source_project(&"p".repeat(201)).is_err());
    }
}
