// SPDX-License-Identifier: Apache-2.0
//! The checks of a mini-tool. They say what will not work in its frame before anyone approves it.
//!
//! The frame itself blocks files, the network, storage, forms and dialogs, whatever the checks see. It cannot stop a
//! script that moves the frame to another address with what a visitor typed: that check reads the usual ways to write
//! it, and a script that hides one gets past it. So a person reads the code and tries the tool before the approval.

use super::patterns::{
    DIALOG, FORM, IMPORTED_STYLE, LINKED_FILE, NETWORK_CALL, OUTSIDE_LINK, OUTSIDE_SOURCE,
    OUTSIDE_URL, REFRESH_TAG, SCRIPTED_NAVIGATION, STORAGE, WHOLE_PAGE,
};
use super::{Check, blocking, warning};

const PAGE: &str = "The mini-tool is a whole page. Give only what goes inside <body>: Pinler adds the page around it.";
const FILE: &str = "The mini-tool loads a file from another site, which its frame blocks. Put the script, styles and images in the tool itself.";
const NAVIGATION: &str = "The mini-tool moves its frame to another address, which could send what the visitor typed to another site. A tool stays on its own page.";
const STORED: &str = "The mini-tool uses browser storage or cookies, which its frame refuses, so its script stops there. Keep values in variables.";
const FORMS: &str = "The mini-tool has a form, and its frame never submits forms. Work out the result when a field changes or a button is pressed.";
const DIALOGS: &str = "The mini-tool opens an alert, confirm or prompt box, which its frame blocks. Show the message in the tool.";
const LINK: &str = "A link in the mini-tool opens the other site inside the small frame. Link to it from the article text instead.";

pub(super) fn checks(html: &str) -> Vec<Check> {
    let has = |code: &str, sentence: &str, found: bool| found.then(|| blocking(code, sentence));
    let may = |code: &str, sentence: &str, found: bool| found.then(|| warning(code, sentence));
    let found = [
        has("tool-document", PAGE, WHOLE_PAGE.is_in(html)),
        has("tool-outside-file", FILE, loads_a_file(html)),
        network(html),
        has("tool-navigation", NAVIGATION, moves_its_frame(html)),
        has("tool-storage", STORED, STORAGE.is_in(html)),
        may("tool-form", FORMS, FORM.is_in(html)),
        may("tool-dialog", DIALOGS, DIALOG.is_in(html)),
        may("tool-link", LINK, OUTSIDE_LINK.is_in(html)),
    ];
    found.into_iter().flatten().collect()
}

fn loads_a_file(html: &str) -> bool {
    let patterns = [&OUTSIDE_SOURCE, &LINKED_FILE, &IMPORTED_STYLE, &OUTSIDE_URL];
    patterns.iter().any(|pattern| pattern.is_in(html))
}

fn moves_its_frame(html: &str) -> bool {
    SCRIPTED_NAVIGATION.is_in(html) || REFRESH_TAG.is_in(html)
}

fn network(html: &str) -> Option<Check> {
    let call = NETWORK_CALL.first(html)?;
    let call = call.trim_end_matches('(').trim_end();
    let sentence = format!(
        "The mini-tool calls the network ({call}), which its frame blocks. A tool works only with what the visitor enters."
    );
    Some(blocking("tool-network", sentence))
}
