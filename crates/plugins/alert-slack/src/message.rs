// SPDX-License-Identifier: Apache-2.0
//! An alert in the markup of a Slack message.

use ever_pinler_alert_sink_api::AlertEvent;
use ever_pinler_alert_text::{AlertText, Link};

/// The text of the message: the headline in bold, the time, what the alert says beside it, and a line for each place it
/// leads to.
pub(crate) fn text(event: &AlertEvent, origin: Option<&str>) -> String {
    let words = AlertText::of(event, origin);
    let leads = words.leads(link);
    let mut lines = vec![
        format!("*{}*", escaped(&words.headline)),
        escaped(&words.observed),
    ];
    lines.extend(words.details.iter().map(|line| escaped(line)));
    lines.extend(leads);
    lines.join("\n")
}

fn link(Link { label, url }: &Link) -> String {
    format!("<{}|{}>", escaped(url), escaped(label))
}

/// Slack reads these three characters as its own signs in the text of a message, the addresses of links included.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use ever_pinler_alert_sink_api::testing::conformance::event;

    use super::*;

    #[test]
    fn what_an_alert_says_beside_stands_before_its_links() {
        let mut weekly = event(1, "visibility-weekly");
        weekly.run_id = None;
        weekly.details = vec!["Visibility: 42% & rising.".to_owned()];
        let text = text(&weekly, Some("https://app.example.com"));
        let expected = [
            "*Your week in the answers of the engines*",
            "Observed 2026-03-02 at 08:55 UTC.",
            "Visibility: 42% &amp; rising.",
        ];
        assert_eq!(text.lines().take(3).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_sign_of_slack_in_an_address_is_no_sign_in_the_message() {
        let text = text(&event(1, "run-failed"), Some("https://research&co.example"));
        let link = "<https://research&amp;co.example/projects/0195a000-0000-7000-8000-00000000b001/runs/0195a000-0000-7000-8000-00000000c001|Open the run>";
        assert_eq!(text.lines().nth(2), Some(link));
        assert_eq!(
            escaped("<!channel> & <@U1>"),
            "&lt;!channel&gt; &amp; &lt;@U1&gt;"
        );
    }
}
