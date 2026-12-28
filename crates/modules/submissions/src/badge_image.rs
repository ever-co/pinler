// SPDX-License-Identifier: Apache-2.0
//! The image of the listing badge: an SVG drawn from the number of live listings alone, so no text of the workspace
//! ever reaches it.

const LABEL: &str = "listed on";
const HEIGHT: u32 = 20;
const PADDING: u32 = 6;
/// How wide Verdana draws a digit at 11px. `textLength` holds each word to its width in every renderer, so a reader
/// without the font sees the same badge.
const DIGIT_WIDTH: f64 = 7.0;
const LABEL_COLOR: &str = "#555555";
const VALUE_COLOR: &str = "#2453c7";

/// How wide Verdana draws each other character the badge uses, in pixels at 11px.
fn character_width(character: char) -> f64 {
    match character {
        ' ' => 3.9,
        'd' => 6.9,
        'e' => 6.6,
        'i' | 'l' => 3.0,
        'n' => 7.0,
        'o' => 6.7,
        's' => 5.7,
        't' => 4.3,
        'y' => 6.5,
        _ => DIGIT_WIDTH,
    }
}

/// What the badge says on its right: on how many sites the product is listed.
pub(crate) fn value(count: u64) -> String {
    match count {
        0 => "no sites yet".to_owned(),
        1 => "1 site".to_owned(),
        _ => format!("{count} sites"),
    }
}

fn title(count: u64) -> String {
    if count == 0 {
        return "Not listed on any site yet".to_owned();
    }
    format!("Listed on {}", value(count))
}

/// A text as it may stand in the markup, though the badge only ever writes its own words and a number.
pub(crate) fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            '\'' => written.push_str("&#39;"),
            other => written.push(other),
        }
    }
    written
}

fn text_width(text: &str) -> u32 {
    let total: f64 = text.chars().map(character_width).sum();
    // The width of a few words is far below the largest whole number.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rounded = total.round() as u32;
    rounded
}

fn word(text: &str, left: u32) -> String {
    let width = text_width(text);
    let middle = f64::from(left + PADDING) + f64::from(width) / 2.0;
    let text = escaped(text);
    format!(r#"<text x="{middle}" y="14" textLength="{width}">{text}</text>"#)
}

/// The badge for so many live listings.
pub(crate) fn image(count: u64) -> String {
    let value = value(count);
    let label_width = text_width(LABEL) + PADDING * 2;
    let value_width = text_width(&value) + PADDING * 2;
    let width = label_width + value_width;
    let title = escaped(&title(count));
    [
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{HEIGHT}" role="img" aria-label="{title}">"#
        ),
        format!("<title>{title}</title>"),
        format!(r#"<rect width="{label_width}" height="{HEIGHT}" fill="{LABEL_COLOR}"/>"#),
        format!(
            r#"<rect x="{label_width}" width="{value_width}" height="{HEIGHT}" fill="{VALUE_COLOR}"/>"#
        ),
        r##"<g fill="#ffffff" font-family="Verdana,Geneva,DejaVu Sans,sans-serif" font-size="11" text-anchor="middle">"##
            .to_owned(),
        word(LABEL, 0),
        word(&value, label_width),
        "</g>".to_owned(),
        "</svg>".to_owned(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{GoldenError, cases, check};

    use super::{escaped, image, value};

    #[test]
    fn the_badge_says_on_how_many_sites_as_before() -> Result<(), GoldenError> {
        check(
            cases!("submissions/listing-badge-value"),
            |(count,): (u64,)| value(count),
        )
    }

    #[test]
    fn the_badge_image_is_drawn_as_before() -> Result<(), GoldenError> {
        check(
            cases!("submissions/listing-badge-image"),
            |(count,): (u64,)| image(count),
        )
    }

    #[test]
    fn the_badge_holds_no_link_script_or_picture() {
        let drawn = image(12);
        for unsafe_part in ["<script", "href=", "xlink", "<image", "url("] {
            assert!(!drawn.contains(unsafe_part), "{unsafe_part}");
        }
        assert!(drawn.contains("<title>Listed on 12 sites</title>"));
    }

    #[test]
    fn a_text_in_the_badge_cannot_open_markup() {
        assert_eq!(
            escaped(r#"<a href="x">&'"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
        assert_eq!(escaped("12 sites"), "12 sites");
    }
}
