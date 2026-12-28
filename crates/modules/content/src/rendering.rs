// SPDX-License-Identifier: Apache-2.0
//! The HTML of an article, made beside the threads that answer requests: a long article takes a second or two.

use ever_pinler_article_output::{HtmlOptions, NofollowRule, TooLongError, article_html};

use crate::drafts::Draft;

/// Why an article has no HTML.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NoHtml {
    /// It holds more than the server works on. The sentence is for the person and names the lines.
    #[error("{0}")]
    TooLong(#[from] TooLongError),
    /// The work ended early. The text is for the log.
    #[error("the HTML of an article was not finished: {0}")]
    Unfinished(String),
}

/// The body of an article as sites show it. `nofollow` says which links search engines are told not to follow.
pub(crate) async fn html_of(
    draft: &Draft,
    nofollow: Option<NofollowRule>,
) -> Result<String, NoHtml> {
    let (markdown, tool) = (draft.markdown.clone(), draft.tool.clone());
    let work = move || {
        let options = HtmlOptions {
            tool: tool.as_ref(),
            nofollow: nofollow.as_ref(),
            ..HtmlOptions::default()
        };
        article_html(&markdown, &options)
    };
    let done = tokio::task::spawn_blocking(work).await;
    let html = done.map_err(|stopped| NoHtml::Unfinished(stopped.to_string()))?;
    Ok(html?)
}
