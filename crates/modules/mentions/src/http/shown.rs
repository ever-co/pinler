// SPDX-License-Identifier: Apache-2.0
//! The record a change is about, as a person sees it when a tool that runs at once has to wait for them: its reading
//! tool, and the values that name it. The values of the call are shown with it.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;

/// A thread with a page, with everything it says so far by its subject.
pub(super) fn thread(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_outreach_thread"))
        .shows("Site", "messages[].prospect.host")
        .shows("Goes to", "messages[].recipient")
        .shows("Subject", "messages[].subject")
}

/// One reply in a thread.
pub(super) fn reply(words: &str) -> Decision {
    thread(words).shows("Reply", "replies[id=input.replyId].text")
}

/// A pitch to a page.
pub(super) fn pitch(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_pitch"))
        .shows("Site", "prospect.host")
        .shows("Page", "prospect.title")
        .shows("Goes to until now", "recipient")
        .shows("Subject until now", "subject")
}

/// A page to write to.
pub(super) fn prospect(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_prospect"))
        .shows("Site", "host")
        .shows("Page", "title")
}

/// A page that answers cite.
pub(super) fn cited_page(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_cited_pages"))
        .shows("Page", "pages[pageId=input.pageId].url")
}

/// The questions of buyers that are saved.
pub(super) fn questions(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_buyer_questions"))
        .shows("Questions", "questions[].question")
}
