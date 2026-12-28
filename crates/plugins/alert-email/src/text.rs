// SPDX-License-Identifier: Apache-2.0
//! The words of an alert by mail, as people read them before.

use ever_pinler_alert_sink_api::AlertEvent;
use ever_pinler_alert_text::AlertText;

const FOOTER: &str = "This address is on the research alert list of a Pinler workspace.";

/// The subject of the message.
pub(crate) fn subject(event: &AlertEvent) -> String {
    let AlertText { headline, .. } = AlertText::of(event, None);
    format!("Pinler alert: {headline}")
}

/// The text of the message. With the origin of the web workspace it links to the project; without it, it names it.
pub(crate) fn body(event: &AlertEvent, origin: Option<&str>) -> String {
    let words = AlertText::of(event, origin);
    let leads = words.leads(|link| format!("{}: {}", link.label, link.url));
    let mut lines = vec![
        format!("{}.", words.headline),
        words.observed,
        String::new(),
    ];
    if !words.details.is_empty() {
        lines.extend(words.details);
        lines.push(String::new());
    }
    lines.extend(leads);
    lines.push(String::new());
    lines.push(FOOTER.to_owned());
    lines.join("\n")
}

#[cfg(test)]
mod tests;
