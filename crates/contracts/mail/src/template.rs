// SPDX-License-Identifier: Apache-2.0
//! The templates of a message: a subject, a text, and the same as HTML.
//!
//! A value put into the HTML is escaped, a value put into the text and the subject is not, because a mail program shows
//! those as they are. A value the template names and the caller did not give is an error, so a message never goes out
//! with a hole in it.

use minijinja::syntax::SyntaxConfig;
use minijinja::{AutoEscape, Environment, UndefinedBehavior};
use serde::Serialize;

/// The three parts of one kind of message, each a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    /// Its name, for errors.
    pub name: &'static str,
    /// The subject, one line.
    pub subject: &'static str,
    /// The text.
    pub text: &'static str,
    /// The HTML, when the message has one.
    pub html: Option<&'static str>,
}

/// A template filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// The subject.
    pub subject: String,
    /// The text.
    pub text: String,
    /// The HTML.
    pub html: Option<String>,
}

/// Why a template could not be filled in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the template {template} ({part}): {reason}")]
pub struct TemplateError {
    /// The name of the template.
    pub template: &'static str,
    /// Which part: subject, text or html.
    pub part: &'static str,
    /// What went wrong.
    pub reason: String,
}

impl Template {
    /// A message of text only.
    #[must_use]
    pub const fn text(name: &'static str, subject: &'static str, text: &'static str) -> Self {
        Self {
            name,
            subject,
            text,
            html: None,
        }
    }

    /// The same message with HTML beside the text.
    #[must_use]
    pub const fn with_html(mut self, html: &'static str) -> Self {
        self.html = Some(html);
        self
    }

    /// Fills the template in with these values.
    pub fn render(&self, values: &impl Serialize) -> Result<Rendered, TemplateError> {
        let values = minijinja::Value::from(minijinja::value::Serde(values));
        let subject = self.part("subject", self.subject, AutoEscape::None, &values)?;
        if subject.contains(['\r', '\n']) {
            let reason = "the subject has more than one line".to_owned();
            return Err(self.error("subject", reason));
        }
        let text = self.part("text", self.text, AutoEscape::None, &values)?;
        let html = self
            .html
            .map(|html| self.part("html", html, AutoEscape::Html, &values))
            .transpose()?;
        Ok(Rendered {
            subject,
            text,
            html,
        })
    }

    fn part(
        &self,
        part: &'static str,
        source: &str,
        escape: AutoEscape,
        values: &minijinja::Value,
    ) -> Result<String, TemplateError> {
        let mut environment = Environment::new();
        environment.set_undefined_behavior(UndefinedBehavior::Strict);
        let failed = |error: minijinja::Error| self.error(part, error.to_string());
        let syntax = SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()
            .map_err(failed)?;
        environment.set_syntax(syntax);
        environment.set_auto_escape_callback(move |_| escape.clone());
        let template = environment.template_from_str(source).map_err(failed)?;
        template.render(values).map_err(failed)
    }

    fn error(&self, part: &'static str, reason: String) -> TemplateError {
        TemplateError {
            template: self.name,
            part,
            reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SIGN_IN: Template = Template::text(
        "sign-in",
        "Sign in to {{ product }}",
        "Open this single-use link to sign in. It expires in ten minutes.\n\n{{ url }}\n",
    )
    .with_html("<p>Open this single-use link to sign in.</p>\n<p><a href=\"{{ url }}\">{{ url }}</a></p>\n");

    #[test]
    fn the_html_is_escaped_and_the_text_is_not() {
        let values =
            json!({ "product": "Pinler & Co", "url": "https://app.example.com/a?b=1&c=<2>" });
        let rendered = SIGN_IN.render(&values).expect("a message");
        assert_eq!(rendered.subject, "Sign in to Pinler & Co");
        let text = "Open this single-use link to sign in. It expires in ten minutes.\n\n\
                    https://app.example.com/a?b=1&c=<2>\n";
        assert_eq!(rendered.text, text);
        let html = rendered.html.expect("html");
        assert!(
            html.contains("href=\"https:&#x2f;&#x2f;app.example.com&#x2f;a?b=1&amp;c=&lt;2&gt;\""),
            "{html}"
        );
        assert!(!html.contains("<2>"), "{html}");
    }

    #[test]
    fn a_missing_value_is_an_error_and_never_a_hole() {
        let refused = SIGN_IN
            .render(&json!({ "product": "Pinler" }))
            .expect_err("no url");
        assert_eq!((refused.template, refused.part), ("sign-in", "text"));
    }

    #[test]
    fn a_value_cannot_add_a_line_to_the_subject() {
        let values = json!({ "product": "Pinler\r\nBcc: all@example.com", "url": "https://app.example.com" });
        let refused = SIGN_IN.render(&values).expect_err("two lines");
        assert_eq!(refused.part, "subject");
    }
}
