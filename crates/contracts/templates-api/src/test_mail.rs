// SPDX-License-Identifier: Apache-2.0
//! A finished message that says in its first line that it is a test.

use ever_pinler_core::language::Language;

use crate::finished::{FinishedMessage, NumberedLink};

/// A message with "Test mail" in its first line.
///
/// It only writes itself. It has no mark and becomes no [`FinishedMessage`] again, so nobody takes it for the message that
/// a person said yes to.
#[derive(Debug, Clone, Copy)]
pub struct TestMail<'a>(&'a FinishedMessage);

impl FinishedMessage {
    /// This message as a test: for somebody who sends it to themselves, and for a sender whose domain is not proven.
    #[must_use]
    pub const fn as_a_test(&self) -> TestMail<'_> {
        TestMail(self)
    }
}

impl TestMail<'_> {
    /// The plain text, as [`FinishedMessage::text`] writes it.
    pub fn text(&self, address: impl Fn(u16, &NumberedLink) -> String) -> String {
        let (_, line) = self.line();
        format!("{line}\n\n{}", self.0.text(address))
    }

    /// The HTML, as [`FinishedMessage::html`] writes it.
    pub fn html(&self, address: impl Fn(u16, &NumberedLink) -> String) -> String {
        let (language, line) = self.line();
        let line = format!(
            "<p lang=\"{language}\" style=\"margin:0;padding:12px 24px;font-family:Arial,Helvetica,sans-serif;\
             font-size:14px;line-height:20px;text-align:center;background-color:#FFF4CE;color:#1A1A1A\">{line}</p>\n"
        );
        let mut page = self.0.html(address);
        page.insert_str(start_of_body(&page), &line);
        page
    }

    /// The line and the language it is in: English, until somebody has read a translation.
    fn line(self) -> (&'static str, &'static str) {
        let language = self.0.parts().language.as_ref().map(Language::as_str);
        match language.and_then(|language| language.split('-').next()) {
            Some("de") => ("de", "Testmail"),
            _ => ("en", "Test mail"),
        }
    }
}

/// Where the first thing on a page stands. Words of a text are escaped, so nothing in them looks like this tag.
fn start_of_body(page: &str) -> usize {
    let body = page.find("<body").and_then(|tag| {
        let end = page[tag..].find(">\n")?;
        Some(tag + end + ">\n".len())
    });
    body.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use ever_pinler_approvals_api::{Fingerprint, PurposeKind};

    use super::*;
    use crate::finished::{GoesTo, MessageParts, Part};

    fn message(html: &str, language: Option<&str>) -> FinishedMessage {
        let parts = MessageParts {
            subject: "Hello".to_owned(),
            preview: String::new(),
            text: vec![Part::Ready("Leave: ".to_owned()), Part::Link(1)],
            html: vec![Part::Ready(html.to_owned()), Part::Link(1)],
            links: vec![NumberedLink {
                goes_to: GoesTo::WayOut,
            }],
            footer: PurposeKind::Marketing,
            mark: Fingerprint::parse("a".repeat(64)).expect("a fingerprint"),
            version: None,
            language: language.map(|one| Language::parse(one).expect("a language")),
        };
        FinishedMessage::from_parts(parts).expect("a message")
    }

    #[test]
    fn a_test_says_so_first_and_then_what_the_message_says() {
        let message = message("<body style=\"margin:0\">\n<p>Hello</p> ", None);
        let address = |number: u16, _: &NumberedLink| format!("https://go.example.com/{number}");
        let test = message.as_a_test();
        assert_eq!(
            test.text(address),
            "Test mail\n\nLeave: https://go.example.com/1"
        );
        let html = test.html(address);
        let (before, rest) = html.split_once("<p lang=\"en\"").expect("the line");
        assert_eq!(before, "<body style=\"margin:0\">\n");
        let (line, rest) = rest.split_once('\n').expect("a line");
        assert!(line.ends_with(">Test mail</p>"), "{line}");
        assert_eq!(rest, "<p>Hello</p> https://go.example.com/1");
        assert_eq!([before, rest].concat(), message.html(address));
    }

    #[test]
    fn the_line_is_in_the_language_of_the_message_where_there_are_words_for_it() {
        let languages = [
            (Some("de"), "Testmail"),
            (Some("de-AT"), "Testmail"),
            (Some("den"), "Test mail"),
            (Some("fr"), "Test mail"),
            (None, "Test mail"),
        ];
        for (language, line) in languages {
            let message = message("Hello ", language);
            let text = message.as_a_test().text(|_, _| String::new());
            assert_eq!(text.lines().next(), Some(line), "{language:?}");
            let html = message.as_a_test().html(|_, _| String::new());
            assert!(html.starts_with("<p lang="), "{language:?}: {html}");
            assert!(html.contains(&format!(">{line}</p>\nHello ")), "{html}");
        }
    }
}
