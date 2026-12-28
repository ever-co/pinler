// SPDX-License-Identifier: Apache-2.0
//! The tags of a page that prove whose it is.

use ever_pinler_ownership_proof_api::NAME;
use html5gum::{DefaultEmitter, StartTag, Token, Tokenizer};

/// What stands inside is no part of the page yet.
const TEMPLATE: &[u8] = b"template";

/// What the ownership tags of a page hold, in the order of the page. A tag without a value gives an empty one.
///
/// Only an element of the page counts. The same words in a comment, a script, a title or the value of an attribute are
/// text, which may be that of a visitor.
#[must_use]
pub fn ownership_values(html: &str) -> Vec<String> {
    let mut emitter = DefaultEmitter::default();
    // Lets it read what a script, a style or a title holds as their text.
    emitter.naively_switch_states(true);
    let mut templates = 0_usize;
    let mut values = Vec::new();
    for token in Tokenizer::new_with_emitter(html, emitter) {
        let Ok(token) = token;
        match token {
            Token::StartTag(tag) if *tag.name == *TEMPLATE => templates += 1,
            Token::EndTag(tag) if *tag.name == *TEMPLATE => templates = templates.saturating_sub(1),
            Token::StartTag(tag) if templates == 0 => values.extend(value_of(&tag)),
            _ => {}
        }
    }
    values
}

/// The value of a tag, when it is one of these.
fn value_of(tag: &StartTag<()>) -> Option<String> {
    if *tag.name != *b"meta" {
        return None;
    }
    let attribute = |name: &[u8]| {
        let written = tag.attributes.get(name);
        written.map_or_else(String::new, |value| {
            String::from_utf8_lossy(value).trim().to_owned()
        })
    };
    let is_ours = attribute(b"name").eq_ignore_ascii_case(NAME);
    is_ours.then(|| attribute(b"content"))
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::cases;
    use serde_json::{Value, json};

    use super::*;

    /// Where the old product read something else, because it looked for the letters of a tag and not for an element.
    fn differs(html: &str) -> Option<Value> {
        let tag = "<meta name=\"pinler-site-verification\"";
        let in_a_comment = format!("<!-- {tag} content=\"one\"> -->");
        let said_twice = format!("{tag} content=\"one\" content=\"two\">");
        let with_a_bracket = format!("{tag} content=\"a>b\">");
        match html {
            _ if html == in_a_comment => Some(json!([])),
            _ if html == said_twice => Some(json!(["one"])),
            _ if html == with_a_bracket => Some(json!(["a>b"])),
            _ => None,
        }
    }

    #[test]
    fn the_tags_are_read_as_before() {
        let recorded = cases!("projects/ownership-tags");
        let recorded: Value = serde_json::from_str(recorded.text).expect("recorded cases");
        let recorded = recorded["cases"].as_array().expect("cases");
        let mut different = 0;
        for case in recorded {
            let html = case["input"][0].as_str().expect("a page");
            let expected = differs(html);
            different += usize::from(expected.is_some());
            let expected = expected.unwrap_or_else(|| case["output"].clone());
            assert_eq!(json!(ownership_values(html)), expected, "{html}");
        }
        assert!(recorded.len() > 20, "{}", recorded.len());
        assert_eq!(different, 3);
    }

    #[test]
    fn the_words_of_a_tag_in_a_text_are_no_tag() {
        let tag = "<meta name='pinler-site-verification' content='one'>";
        for text in [
            format!("<head><!-- {tag} --></head>"),
            format!("<script>const example = \"{tag}\";</script>"),
            format!("<script type=\"application/json\">{{\"comment\":\"{tag}\"}}</script>"),
            format!("<style>{tag}</style>"),
            format!("<title>{tag}</title>"),
            format!("<textarea>{tag}</textarea>"),
            format!("<noscript>{tag}</noscript>"),
            format!("<iframe>{tag}</iframe>"),
            format!("<template><p>{tag}</p><template></template>{tag}</template>"),
            format!("<div title=\"{tag}\"></div>"),
            "<p>&lt;meta name='pinler-site-verification' content='one'&gt;</p>".to_owned(),
            format!("<!-- never closed {tag}"),
        ] {
            assert_eq!(ownership_values(&text), Vec::<String>::new(), "{text}");
        }
        for page in [
            format!("<!-- a note --><head><script>let a = 1;</script>{tag}</head>"),
            format!("<body><template></template>{tag}</body>"),
        ] {
            assert_eq!(ownership_values(&page), ["one"], "{page}");
        }
    }
}
