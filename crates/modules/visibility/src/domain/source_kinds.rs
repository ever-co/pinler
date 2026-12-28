// SPDX-License-Identifier: Apache-2.0
//! What kind of site a cited domain is. A person's own word for it wins. Without one the brand and its competitors are
//! what they are, and a few plain rules read the name of the site; what no rule knows is `other`.

/// The kinds Pinler gives by itself.
pub(crate) const OWN: &str = "own";
pub(crate) const COMPETITOR: &str = "competitor";
pub(crate) const OTHER: &str = "other";
pub(crate) const COMMUNITY: &str = "community";
pub(crate) const SHOP: &str = "shop";

/// The longest name of a kind.
const LONGEST: usize = 40;
pub(crate) const BAD_KIND: &str = "A kind has 1 to 40 characters.";
pub(crate) const OWNED_KIND: &str = "Whose site this is follows from the domains of your brand and its competitors. Mark the domain for a company \
     instead.";

/// A part of a host that says what stands there, as in `blog.example.com`.
const PARTS: [(&str, &[&str]); 8] = [
    ("blog", &["blog", "blogs"]),
    (
        COMMUNITY,
        &["community", "discuss", "forum", "forums", "groups"],
    ),
    ("directory", &["directory", "listings", "reviews"]),
    ("news", &["news"]),
    ("press", &["newsroom", "press"]),
    ("reference", &["docs", "help", "support", "wiki"]),
    (SHOP, &["shop", "store"]),
    ("video", &["tv", "video", "videos"]),
];

/// The end of a site's own name that says it, as in `exampleherald.com`.
const ENDS: [(&str, &[&str]); 5] = [
    ("blog", &["blog"]),
    (COMMUNITY, &["community", "forum"]),
    ("directory", &["directory", "reviews"]),
    ("news", &["gazette", "herald", "tribune"]),
    ("reference", &["pedia", "wiki"]),
];

/// Ends that also close other words, such as `workshop` and `renews`: they count after a hyphen only.
const LAST_WORDS: [(&str, &[&str]); 3] = [
    ("news", &["news"]),
    (SHOP, &["shop", "store"]),
    ("video", &["video"]),
];

/// Last parts only public bodies and schools get, alone or before a country, as in `.gov` and `.ac.uk`.
const PUBLIC: [&str; 5] = ["ac", "edu", "gov", "gouv", "mil"];

/// The kind a name gives away.
pub(crate) fn by_name(domain: &str) -> &'static str {
    let parts: Vec<&str> = domain.split('.').collect();
    let Some((last, names)) = parts.split_last() else {
        return OTHER;
    };
    let country = |end: &str| end.len() == 2;
    let before_country = names.last().filter(|_| country(last));
    let is_public = |part: &&str| PUBLIC.contains(part);
    if PUBLIC.contains(last) && !country(last) || before_country.is_some_and(is_public) {
        return "public";
    }
    let of_part = |part: &&str| {
        let found = PARTS.iter().find(|(_, words)| words.contains(part));
        found.map(|(kind, _)| *kind)
    };
    if let Some(kind) = names.iter().find_map(of_part) {
        return kind;
    }
    let of_end = |part: &&str| {
        let ends = |words: &[&str]| words.iter().any(|word| part.ends_with(word));
        let found = ENDS.iter().find(|(_, words)| ends(words));
        found.map(|(kind, _)| *kind)
    };
    let of_last_word = |part: &&str| {
        let (_, word) = part.rsplit_once('-')?;
        let found = LAST_WORDS.iter().find(|(_, words)| words.contains(&word));
        found.map(|(kind, _)| *kind)
    };
    let of_name = |part: &&str| of_end(part).or_else(|| of_last_word(part));
    names.iter().find_map(of_name).unwrap_or(OTHER)
}

/// A kind as a person writes it: a kind Pinler knows in its own form, any other with its spaces in order. Whose site it
/// is cannot be written: it holds for a project, a kind for the whole workspace.
pub(crate) fn written(kind: &str) -> Result<String, &'static str> {
    let kind = kind.split_whitespace().collect::<Vec<_>>().join(" ");
    if kind.is_empty() || kind.chars().count() > LONGEST {
        return Err(BAD_KIND);
    }
    let known = PARTS.iter().map(|(known, _)| *known);
    let mut known = known.chain([OTHER, "public", "social"]);
    let small = kind.to_lowercase();
    if [OWN, COMPETITOR].contains(&small.as_str()) {
        return Err(OWNED_KIND);
    }
    Ok(if known.any(|known| known == small) {
        small
    } else {
        kind
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gives_a_kind_away_only_where_it_says_so() {
        let cases = [
            ("blog.example.com", "blog"),
            ("thesalonblog.example", "blog"),
            ("forum.example.org", "community"),
            ("news.example.co.uk", "news"),
            ("exampleherald.com", "news"),
            ("salonreviews.example", "directory"),
            ("en.wiki.example.org", "reference"),
            ("city.gov", "public"),
            ("health.gov.uk", "public"),
            ("www.school.ac.uk", "public"),
            ("example.ac", "other"),
            ("newspaper.example.com", "other"),
            ("salon-news.example", "news"),
            ("salon-shop.example", "shop"),
            ("workshop.example", "other"),
            ("bookstore.example", "other"),
            ("renews.example", "other"),
            ("example.com", "other"),
            ("shop", "other"),
        ];
        for (domain, kind) in cases {
            assert_eq!(by_name(domain), kind, "{domain}");
        }
    }

    #[test]
    fn a_kind_a_person_writes_keeps_its_form_unless_pinler_knows_it() {
        assert_eq!(
            written("  Partner   sites "),
            Ok("Partner sites".to_owned())
        );
        assert_eq!(written("News"), Ok("news".to_owned()));
        assert_eq!(written("Own"), Err(OWNED_KIND));
        assert_eq!(written("competitor"), Err(OWNED_KIND));
        assert_eq!(written("   "), Err(BAD_KIND));
        assert_eq!(written(&"x".repeat(41)), Err(BAD_KIND));
    }
}
