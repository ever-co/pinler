// SPDX-License-Identifier: Apache-2.0
//! The fences around texts from outside. The tags of a fence are taken out of its text, so nothing in it can end the
//! fence early or open another.

use ever_pinler_text_rules::characters::is_space;

/// The first message of a thread.
pub(super) const FIRST_EMAIL: Fence = Fence {
    tag: "first-email",
    with_attributes: false,
};
/// A reply. It may hold addresses in the same brackets, which stay.
pub(super) const REPLY: Fence = Fence {
    tag: "reply",
    with_attributes: false,
};
/// A page, which writes tags with attributes.
pub(super) const PAGE: Fence = Fence {
    tag: "page",
    with_attributes: true,
};

/// What an answer or a note says of a page.
pub(super) const FOUND: Fence = Fence {
    tag: "found",
    with_attributes: true,
};

/// The tag that stands around a text from outside.
#[derive(Clone, Copy)]
pub(super) struct Fence {
    tag: &'static str,
    /// Whether a tag that says more than its name is taken out too.
    with_attributes: bool,
}

impl Fence {
    /// The text inside the fence.
    pub(super) fn around(self, text: &str) -> String {
        format!(
            "<{tag}>\n{}\n</{tag}>",
            self.without_tag(text),
            tag = self.tag
        )
    }

    /// The text without the tag, opened or closed, in any case and with spaces in it. What is left is read again,
    /// because two halves around a tag make a new one.
    fn without_tag(self, text: &str) -> String {
        let mut text = text.to_owned();
        loop {
            let cleaned = self.once_without_tag(&text);
            if cleaned.len() == text.len() {
                return cleaned;
            }
            text = cleaned;
        }
    }

    fn once_without_tag(self, text: &str) -> String {
        let mut kept = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find('<') {
            kept.push_str(&rest[..start]);
            let from_mark = &rest[start..];
            let after = self.after_tag(from_mark);
            if after.is_none() {
                kept.push('<');
            }
            rest = after.unwrap_or(&from_mark[1..]);
        }
        kept.push_str(rest);
        kept
    }

    /// What follows the tag a text begins with, or nothing when it begins with another one.
    fn after_tag(self, text: &str) -> Option<&str> {
        let inside = text.strip_prefix('<')?.trim_start_matches(is_space);
        let inside = inside.strip_prefix('/').unwrap_or(inside);
        let (name, rest) = inside
            .trim_start_matches(is_space)
            .split_at_checked(self.tag.len())?;
        if !name.eq_ignore_ascii_case(self.tag) {
            return None;
        }
        if !self.with_attributes {
            return rest.trim_start_matches(is_space).strip_prefix('>');
        }
        let goes_on = rest.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_');
        let (_, after) = rest.split_once('>')?;
        (!goes_on).then_some(after)
    }
}
