// SPDX-License-Identifier: Apache-2.0
//! A persona as a person writes it: a name, and what the buyer does, needs, spends and where.

use ever_pinler_answer_text::keys::name_key;
use ever_pinler_core::problem::Problem;

/// The longest name, as the tables keep it.
const LONGEST_NAME: usize = 160;
/// The longest text of a trait.
const LONGEST_TRAIT: usize = 300;

const NAME_SIZE: &str = "Keep the name of a persona between 1 and 160 characters.";
const TRAIT_SIZE: &str =
    "Keep what a persona does, needs, spends and where at most 300 characters each.";
const SAVED: &str = "This project already has a persona with this name.";

/// The traits of a persona; each is left out when empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Traits {
    pub(crate) role: Option<String>,
    pub(crate) need: Option<String>,
    pub(crate) budget: Option<String>,
    pub(crate) place: Option<String>,
}

/// A persona checked: its name, the key that finds a repeat, and its traits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Persona {
    pub(crate) name: String,
    pub(crate) key: String,
    pub(crate) traits: Traits,
}

fn trait_of(text: Option<&str>) -> Result<Option<String>, Problem> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if text.chars().count() > LONGEST_TRAIT {
        return Err(Problem::new(422, "invalid_persona", TRAIT_SIZE));
    }
    Ok(Some(text.to_owned()))
}

/// The persona as it is kept, or the sentence that says what is wrong with it.
pub(crate) fn written(name: &str, traits: &Traits) -> Result<Persona, Problem> {
    let name = name.trim();
    let key = name_key(name);
    if key.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(Problem::new(422, "invalid_persona", NAME_SIZE));
    }
    let traits = Traits {
        role: trait_of(traits.role.as_deref())?,
        need: trait_of(traits.need.as_deref())?,
        budget: trait_of(traits.budget.as_deref())?,
        place: trait_of(traits.place.as_deref())?,
    };
    Ok(Persona {
        name: name.to_owned(),
        key,
        traits,
    })
}

/// The refusal of a second persona with the same name.
pub(crate) fn already_saved() -> Problem {
    Problem::conflict("persona_saved", SAVED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_trimmed_and_empty_traits_are_left_out() {
        let traits = Traits {
            role: Some(" Owner of a salon ".to_owned()),
            need: Some("  ".to_owned()),
            ..Traits::default()
        };
        let persona = written("  Salon owner ", &traits).expect("a persona");
        assert_eq!(persona.name, "Salon owner");
        assert_eq!(persona.traits.role.as_deref(), Some("Owner of a salon"));
        assert_eq!(persona.traits.need, None);
        assert_eq!(
            persona.key,
            written("salon OWNER", &Traits::default())
                .expect("a persona")
                .key
        );
    }

    #[test]
    fn an_empty_or_long_name_and_a_long_trait_are_refused() {
        assert!(written(" ", &Traits::default()).is_err());
        assert!(written(&"n".repeat(161), &Traits::default()).is_err());
        let long = Traits {
            place: Some("p".repeat(301)),
            ..Traits::default()
        };
        assert!(written("Salon owner", &long).is_err());
    }
}
