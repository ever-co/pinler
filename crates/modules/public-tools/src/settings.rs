// SPDX-License-Identifier: Apache-2.0
//! What the operator sets, under the names of the old server.

use ever_pinler_core::env::{DeclaredEnv, EnvVar};

/// Turns every tool off.
pub(crate) const SWITCH: &str = "PINLER_PUBLIC_TOOLS";
/// The pages of other sites that may read an answer. The host reads it, for every operation that lets them.
pub(crate) const ORIGINS: &str = "PINLER_PUBLIC_TOOLS_ORIGINS";
/// The header with the address of a visitor. The host reads it, for every limit that counts a network.
pub(crate) const CLIENT_HEADER: &str = "PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER";
/// The addresses the crawler calls from.
pub(crate) const CRAWLER_ADDRESSES: &str = "PINLER_CRAWLER_ADDRESSES";

/// The address of the writing model, without `/chat/completions`.
pub(crate) const MODEL_ADDRESS: &str = "PINLER_PUBLIC_TOOLS_MODEL_URL";
/// The name of the writing model.
pub(crate) const MODEL: &str = "PINLER_PUBLIC_TOOLS_MODEL";
/// The key of the writing model.
pub(crate) const MODEL_KEY: &str = "PINLER_PUBLIC_TOOLS_MODEL_KEY";
/// How often a day the writing model is asked, for everybody together.
pub(crate) const MODEL_DAILY: &str = "PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT";

/// How often a day the keyword supplier is asked, for everybody together.
pub(crate) const KEYWORDS_DAILY: &str = "PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT";

const WRITINGS_A_DAY: i32 = 300;
/// An account of a supplier can be there for research alone, so the operator opens it to visitors himself.
const LOOKUPS_A_DAY: i32 = 0;
const OFF: [&str; 4] = ["off", "false", "0", "no"];

/// The variables, for the manifest.
pub(crate) fn variables() -> Vec<EnvVar> {
    vec![
        EnvVar::optional(
            SWITCH,
            "Whether the free tools answer. off, false, 0 or no turns them off.",
        ),
        EnvVar::optional(
            ORIGINS,
            "The websites whose pages may call the free tools from a browser, comma-separated. * allows any. Default: \
             https://pinler.com,https://www.pinler.com",
        ),
        EnvVar::optional(
            CLIENT_HEADER,
            "The header a proxy writes the address of a visitor into, such as cf-connecting-ip. Its last entry counts. \
             Name only a header your own proxy sets on every request.",
        ),
        EnvVar::optional(
            CRAWLER_ADDRESSES,
            "The addresses the crawler of this installation calls from, comma-separated, for sites that list who they let in.",
        ),
        EnvVar::optional(
            MODEL_ADDRESS,
            "The address of a server with the /chat/completions interface that writes titles and descriptions, such as \
             https://models.example/v1. It is https, or http on this computer, with no name or password inside.",
        ),
        EnvVar::optional(MODEL, "The name of the model that server writes with."),
        EnvVar::optional(MODEL_KEY, "The key of that server, when it needs one.").secret(),
        EnvVar::optional(
            MODEL_DAILY,
            "How often a day titles and descriptions are written, for everybody together. Default: 300. 0 stops them, and \
             so does a value that is no whole number.",
        ),
        EnvVar::optional(
            KEYWORDS_DAILY,
            "How often a day keywords are looked up with the operator's account of a keyword data supplier, for everybody \
             together. Each lookup of up to 10 keywords is one paid call. Default: 0, which keeps the tool off, and so \
             does a value that is no whole number.",
        ),
    ]
}

/// Whether the operator turned the tools off.
pub(crate) fn are_off(env: &DeclaredEnv) -> bool {
    let value = env.get(SWITCH).unwrap_or_default();
    OFF.contains(&value.to_ascii_lowercase().as_str())
}

/// The addresses the operator publishes for the crawler.
pub(crate) fn crawler_addresses(env: &DeclaredEnv) -> Vec<String> {
    let listed = env.get(CRAWLER_ADDRESSES).unwrap_or_default().split(',');
    let listed = listed.map(str::trim).filter(|address| !address.is_empty());
    listed.map(str::to_owned).collect()
}

/// How often a day the writing model is asked.
pub(crate) fn writings_a_day(env: &DeclaredEnv) -> i32 {
    a_day(env, MODEL_DAILY, WRITINGS_A_DAY)
}

/// How often a day the keyword supplier is asked.
pub(crate) fn lookups_a_day(env: &DeclaredEnv) -> i32 {
    a_day(env, KEYWORDS_DAILY, LOOKUPS_A_DAY)
}

/// The total of a day. It is zero when it is set to nothing or to what is no whole number: a limit on spending that
/// cannot be read must not let more through than the operator meant.
fn a_day(env: &DeclaredEnv, name: &str, unset: i32) -> i32 {
    if env.is_emptied(name) {
        return 0;
    }
    let Some(value) = env.get(name) else {
        return unset;
    };
    let number = value.parse::<u64>().unwrap_or(0);
    i32::try_from(number).unwrap_or(i32::MAX)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;

    use super::*;

    /// The variables of the module with these values, as the host reads them.
    pub(crate) fn env(values: &[(&str, &str)]) -> DeclaredEnv {
        let values = values.iter();
        let values: HashMap<String, String> = values
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let read = Env::from_source(values).declared(&variables());
        read.expect("the variables of the module")
    }

    #[test]
    fn four_words_turn_the_tools_off_and_every_other_value_leaves_them_on() {
        for off in ["off", " OFF ", "false", "0", "No"] {
            assert!(are_off(&env(&[(SWITCH, off)])), "{off}");
        }
        for on in ["", "on", "true", "1", "disabled"] {
            assert!(!are_off(&env(&[(SWITCH, on)])), "{on}");
        }
        assert!(!are_off(&env(&[])));
    }

    #[test]
    fn a_daily_limit_that_is_no_whole_number_lets_nothing_through() {
        for (value, calls) in [
            ("5", 5),
            (" 40 ", 40),
            ("0", 0),
            ("3000000000", i32::MAX),
            ("", 0),
            ("5O", 0),
            ("-1", 0),
            ("2.5", 0),
            ("1,000", 0),
            ("many", 0),
        ] {
            let set = env(&[(MODEL_DAILY, value), (KEYWORDS_DAILY, value)]);
            assert_eq!(writings_a_day(&set), calls, "{value:?}");
            assert_eq!(lookups_a_day(&set), calls, "{value:?}");
        }
        assert_eq!(writings_a_day(&env(&[])), 300);
        assert_eq!(lookups_a_day(&env(&[])), 0);
    }

    #[test]
    fn the_addresses_of_the_crawler_are_a_list_with_commas() {
        let listed = env(&[(CRAWLER_ADDRESSES, " 192.0.2.10, ,2001:db8::1,")]);
        assert_eq!(crawler_addresses(&listed), ["192.0.2.10", "2001:db8::1"]);
        for none in [env(&[]), env(&[(CRAWLER_ADDRESSES, " ")])] {
            assert_eq!(crawler_addresses(&none), Vec::<String>::new());
        }
    }
}
