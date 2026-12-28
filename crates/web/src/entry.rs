// SPDX-License-Identifier: Apache-2.0
//! The one page of the app, which every address of it gets.

use ever_pinler_http::Nonce;

use crate::boot::Boot;

/// The id of the element that holds the boot document. The app reads it there, so its first screen needs no request.
const ELEMENT: &str = "<script type=\"application/json\" id=\"pinler-boot\">";
/// The build may leave this on a script or a style it writes into the page. The nonce of the answer takes its place.
const PLACE_OF_NONCE: &str = "nonce=\"pinler-nonce\"";

/// The page, cut where the boot document goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryPage {
    before: String,
    after: String,
}

impl EntryPage {
    /// The page as it was built, with or without an element for the document.
    pub(crate) fn new(page: &str) -> Self {
        let (before, after) = cut_out(page)
            .or_else(|| Some(page.split_at(page.find("</head>")?)))
            .unwrap_or((page, ""));
        Self {
            before: before.to_owned(),
            after: after.to_owned(),
        }
    }

    /// The page of one answer. Without a document the app asks for it, and shows what went wrong.
    pub(crate) fn with(&self, boot: Option<&Boot>, nonce: &Nonce) -> String {
        let document = boot.and_then(|boot| serde_json::to_string(boot).ok());
        let element = document.map(|document| {
            // The browser ends the element at the first end tag, wherever in a text it stands.
            let document = document.replace('<', "\\u003c");
            format!("{ELEMENT}{document}</script>")
        });
        let element = element.unwrap_or_default();
        let page = format!("{}{element}{}", self.before, self.after);
        page.replace(PLACE_OF_NONCE, &format!("nonce=\"{}\"", nonce.as_str()))
    }
}

/// What is before and after the element the app brings for the document.
fn cut_out(page: &str) -> Option<(&str, &str)> {
    const END: &str = "</script>";
    let id = page.find("id=\"pinler-boot\"")?;
    let start = page[..id].rfind("<script")?;
    let end = id + page[id..].find(END)? + END.len();
    Some((&page[..start], &page[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str = "<script id=\"pinler-boot\" type=\"application/json\">null</script>";

    fn cut(page: &str) -> (String, String) {
        let page = EntryPage::new(page);
        (page.before, page.after)
    }

    #[test]
    fn the_document_goes_where_the_app_has_its_element_or_to_the_end_of_the_head() {
        let parts = |before: &str, after: &str| (before.to_owned(), after.to_owned());
        let held = format!("<head><script src=\"a.js\"></script>{DOCUMENT}<title>x</title></head>");
        let before = "<head><script src=\"a.js\"></script>";
        assert_eq!(cut(&held), parts(before, "<title>x</title></head>"));
        assert_eq!(cut("<head></head><p>"), parts("<head>", "</head><p>"));
        assert_eq!(cut("<p>the app</p>"), parts("<p>the app</p>", ""));
    }

    #[test]
    fn a_page_without_a_document_has_no_element_and_its_nonce() {
        let page = EntryPage::new(&format!("{DOCUMENT}<style nonce=\"pinler-nonce\"></style>"));
        let nonce = Nonce::new().expect("a nonce");
        let expected = format!("<style nonce=\"{}\"></style>", nonce.as_str());
        assert_eq!(page.with(None, &nonce), expected);
    }
}
