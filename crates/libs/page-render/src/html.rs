// SPDX-License-Identifier: Apache-2.0
//! The one place that writes markup. Markup is a text of this program, everything else is escaped.

/// A page while it is written.
#[derive(Debug, Default)]
pub(crate) struct Html(String);

/// A tag that is not closed yet.
pub(crate) struct Tag<'h>(&'h mut Html);

impl Html {
    /// Markup, as it stands in this program.
    pub(crate) fn raw(&mut self, markup: &'static str) {
        self.0.push_str(markup);
    }

    /// Words somebody wrote.
    pub(crate) fn text(&mut self, text: &str) {
        escape(text, &mut self.0);
    }

    /// Begins a tag.
    pub(crate) fn tag(&mut self, name: &'static str) -> Tag<'_> {
        self.0.push('<');
        self.0.push_str(name);
        Tag(self)
    }

    /// The rules of the look. They are made of numbers, colours that were read as such and names of fields.
    pub(crate) fn rules(&mut self, css: &str) {
        // Nothing in them can end the element. A sign that could is left out all the same.
        self.0.extend(css.chars().filter(|sign| *sign != '<'));
    }

    pub(crate) fn finish(self) -> String {
        self.0
    }
}

impl Tag<'_> {
    /// Adds an attribute.
    pub(crate) fn with(self, name: &'static str, value: &str) -> Self {
        self.0.0.push(' ');
        self.0.0.push_str(name);
        self.0.0.push_str("=\"");
        escape(value, &mut self.0.0);
        self.0.0.push('"');
        self
    }

    /// Adds an attribute when there is a value for it.
    pub(crate) fn maybe(self, name: &'static str, value: Option<&str>) -> Self {
        match value {
            Some(value) => self.with(name, value),
            None => self,
        }
    }

    /// Adds an attribute without a value.
    pub(crate) fn flag(self, name: &'static str, is_set: bool) -> Self {
        if is_set {
            self.0.0.push(' ');
            self.0.0.push_str(name);
        }
        self
    }

    /// Closes the tag.
    pub(crate) fn end(self) {
        self.0.0.push('>');
    }
}

/// Writes a text so that a browser reads it as that text, between tags and inside of quotes. Signs that no page may hold
/// are left out.
fn escape(text: &str, into: &mut String) {
    for sign in text.chars() {
        match sign {
            '&' => into.push_str("&amp;"),
            '<' => into.push_str("&lt;"),
            '>' => into.push_str("&gt;"),
            '"' => into.push_str("&quot;"),
            '\'' => into.push_str("&#39;"),
            '\n' | '\t' => into.push(sign),
            // A browser reads it as a new line, and a text field would send another one than it got.
            '\r' => into.push_str("&#13;"),
            _ if is_not_allowed(sign) => {}
            _ => into.push(sign),
        }
    }
}

/// Control signs, and the numbers that Unicode keeps free for programs.
fn is_not_allowed(sign: char) -> bool {
    let number = u32::from(sign);
    sign.is_control() || (0xFDD0..=0xFDEF).contains(&number) || number & 0xFFFE == 0xFFFE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_somebody_wrote_never_becomes_markup() {
        let mut html = Html::default();
        html.tag("p")
            .with("title", "\" onclick='x'")
            .flag("hidden", true)
            .end();
        html.text("<script>&\u{0}\u{7}\u{FFFE}ok\n");
        html.raw("</p>");
        let expected = "<p title=\"&quot; onclick=&#39;x&#39;\" hidden>&lt;script&gt;&amp;ok\n</p>";
        assert_eq!(html.finish(), expected);
    }

    #[test]
    fn a_rule_cannot_end_its_element() {
        let mut html = Html::default();
        html.rules("a{}</style><b>");
        assert_eq!(html.finish(), "a{}/style>b>");
    }
}
