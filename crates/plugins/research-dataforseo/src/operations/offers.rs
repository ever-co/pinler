// SPDX-License-Identifier: Apache-2.0
//! What a workspace can ask, with the form of each question. The keys and the order are those saved work knows.

use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_supplier_evidence::comparison_field;

use super::Operation;
use super::market::Index;

pub(crate) const KEYWORD: &str = "Seed keyword";
pub(crate) const LOCATION: &str = "Provider location code (optional)";
pub(crate) const DEVICE: &str = "Device";
pub(crate) const TARGET: &str = "Target domain (defaults to this project)";
pub(crate) const COMPETITOR: &str = "Competing domain";
pub(crate) const PROMPT: &str = "Buyer question";
pub(crate) const ENGINE: &str = "Model provider";
pub(crate) const MODEL: &str = "Provider model identifier";
const BRAND: &str = "Brand name to match";
pub(crate) const TOPIC: &str = "Buyer topic";
pub(crate) const PLATFORM: &str = "Indexed answer platform";
pub(crate) const SOURCE: &str = "Source domain (defaults to this project)";
pub(crate) const START: &str = "Start date (YYYY-MM-DD)";
pub(crate) const END: &str = "End date (YYYY-MM-DD)";

/// Where a search is made. The first one is taken when nobody chose.
pub(crate) const DEVICES: [&str; 2] = ["desktop", "mobile"];
/// Whose answers are in the market index. The first one is taken when nobody chose.
pub(crate) const PLATFORMS: [&str; 2] = ["google", "chat_gpt"];
/// Whose models can be asked.
pub(crate) const ENGINES: [&str; 4] = ["chat_gpt", "claude", "gemini", PERPLEXITY];
/// The one whose models always search the web, so it is not asked to.
pub(crate) const PERPLEXITY: &str = "perplexity";

/// Every kind of research. One run is one paid question. The old app counted those to the market index as calls.
pub(crate) fn offers() -> Vec<Offer> {
    Operation::ALL.map(offer).into()
}

/// One of them.
pub(super) fn offer(operation: Operation) -> Offer {
    let metering = match operation {
        Operation::Market(_) => Metering::PerCall,
        _ => Metering::PerRun,
    };
    Offer::new(operation.key(), about(operation))
        .metering(metering)
        .fields(form(operation))
}

const fn about(operation: Operation) -> &'static str {
    match operation {
        Operation::Market(Index::Sources) => {
            "Find the domains cited in indexed answers to questions about a topic."
        }
        Operation::Market(Index::History) => {
            "Track monthly source mentions for a domain in an answer index."
        }
        Operation::Keywords => "Research related keywords and their volume, CPC and difficulty.",
        Operation::Rank => "Check project position and competing organic results.",
        Operation::Backlinks => "Inspect referring domains and link totals for a domain.",
        Operation::Links => "Inspect individual inbound links and their anchors.",
        Operation::Domain => "Read a domain’s organic search footprint.",
        Operation::Competitors => "Find domains competing in organic search.",
        Operation::KeywordGap => {
            "Find organic queries where a competing site appears and the project domain is absent from the supplier index."
        }
        Operation::LinkGap => {
            "Find referring domains linking to a competitor but absent from the project backlink profile."
        }
        Operation::Answers => "Collect a web-grounded model API response and available citations.",
    }
}

fn form(operation: Operation) -> Vec<Field> {
    let keyword = || Field::text("keyword", KEYWORD).required();
    let location = || Field::whole("locationCode", LOCATION);
    let target = || Field::text("target", TARGET).says_optional();
    let competitor = || Field::text("competitor", COMPETITOR).required();
    let platform = || Field::select("platform", PLATFORM, Choices::plain(&PLATFORMS));
    match operation {
        Operation::Market(Index::Sources) => {
            let topic = Field::text("keyword", TOPIC).required();
            vec![topic, platform(), location()]
        }
        Operation::Market(Index::History) => vec![
            Field::text("target", SOURCE).says_optional(),
            platform(),
            location(),
            Field::text("dateFrom", START).says_optional(),
            Field::text("dateTo", END).says_optional(),
        ],
        Operation::Keywords => vec![keyword(), location()],
        Operation::Rank => {
            let device = Field::select("device", DEVICE, Choices::plain(&DEVICES));
            vec![keyword(), location(), device]
        }
        Operation::Backlinks | Operation::Links => vec![target()],
        Operation::Domain | Operation::Competitors => vec![target(), location()],
        Operation::KeywordGap => vec![competitor(), location()],
        Operation::LinkGap => vec![competitor()],
        Operation::Answers => vec![
            Field::text("prompt", PROMPT).required(),
            Field::select("engine", ENGINE, Choices::plain(&ENGINES)).required(),
            Field::text("model", MODEL).required(),
            Field::text("brand", BRAND).says_optional(),
            comparison_field(),
        ],
    }
}
