// SPDX-License-Identifier: Apache-2.0
//! The exact output of articles.
//!
//! Sites, feeds and repositories hold what this library writes, and a person approves an article by its hash, so every
//! result is a promise: the same article gives the same bytes on every version of Pinler. The golden files under
//! `tests/golden/content` hold it to that.

mod address;
mod article;
mod file;
mod hash;
mod html;
mod markdown;
mod nofollow;
#[cfg(test)]
mod tests;
mod tool;
mod tree;
mod video;
mod work;

pub use article::{Article, Cover, Tool};
pub use file::{
    FileDetails, FileExtension, FileRuleError, article_file, article_path, checked_branch,
    checked_folder, checked_repository, git_blob_id, mdx_safe, sync_branch, written_date,
};
pub use hash::content_hash;
pub use html::{HtmlOptions, article_html, escape_html};
pub use nofollow::NofollowRule;
pub use tool::{TOOL_POLICY, tool_frame, tool_page};
pub use tree::{Tree, TreeWork, read_tree};
pub use video::{Videos, youtube_video_id, youtube_watch_address};
pub use work::TooLongError;
