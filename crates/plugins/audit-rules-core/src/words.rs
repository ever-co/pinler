// SPDX-License-Identifier: Apache-2.0
//! Small pieces of the sentences of issues.

/// The length a person sees: characters, not bytes.
pub(crate) fn characters(text: &str) -> usize {
    text.chars().count()
}

/// "1 link" or "3 links".
pub(crate) fn count(number: usize, one: &str, many: &str) -> String {
    let word = if number == 1 { one } else { many };
    format!("{number} {word}")
}

/// A text in quotes, cut after 100 characters.
pub(crate) fn quote(text: &str) -> String {
    const LONGEST: usize = 100;
    if characters(text) <= LONGEST {
        return format!("\u{201c}{text}\u{201d}");
    }
    let cut: String = text.chars().take(LONGEST).collect();
    format!("\u{201c}{cut}\u{2026}\u{201d}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_quotes_read_well() {
        assert_eq!(count(1, "link", "links"), "1 link");
        assert_eq!(count(0, "link", "links"), "0 links");
        assert_eq!(quote("Shoes"), "\u{201c}Shoes\u{201d}");
        assert_eq!(characters(&quote(&"a".repeat(300))), 103);
    }
}
