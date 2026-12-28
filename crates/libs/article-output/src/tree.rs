// SPDX-License-Identifier: Apache-2.0
//! The tree of a text, for libraries that look for something in Markdown and write none.

use markdown::ParseOptions;
use markdown::mdast::Node;

use crate::markdown::{read, take_apart};
use crate::work::Work;

/// A text as a tree. It is taken apart node by node when it is dropped, so a deep one does not use up the stack.
#[derive(Debug)]
pub struct Tree(Node);

impl Tree {
    /// The node with all others in it. Their places are bytes of the text.
    #[must_use]
    pub const fn root(&self) -> &Node {
        &self.0
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let children = self.0.children_mut().map(std::mem::take);
        children.into_iter().flatten().for_each(take_apart);
    }
}

/// Reads a text into a tree. None when it cannot be read, or when that would take longer than any article may.
#[must_use]
pub fn read_tree(text: &str, options: ParseOptions) -> Option<Tree> {
    TreeWork::default().read(text, options)
}

/// Reads the pieces of one text, which together may take as long as one article.
pub struct TreeWork(Work);

impl Default for TreeWork {
    fn default() -> Self {
        Self(Work::new())
    }
}

impl std::fmt::Debug for TreeWork {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("TreeWork").finish_non_exhaustive()
    }
}

impl TreeWork {
    /// Reads a piece into a tree, like [`read_tree`]. Once a piece was too much, none behind it is read either.
    #[must_use]
    pub fn read(&self, text: &str, options: ParseOptions) -> Option<Tree> {
        read(text, options, &self.0).map(Tree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deep_text_is_read_and_dropped() {
        let deep = format!("{}a", "> ".repeat(500));
        let tree = read_tree(&deep, ParseOptions::default()).expect("a tree");
        assert!(matches!(tree.root(), Node::Root(_)));
    }

    #[test]
    fn a_text_that_would_take_minutes_is_not_read() {
        let heavy = "*[".repeat(100_000);
        assert!(read_tree(&heavy, ParseOptions::default()).is_none());
        let work = TreeWork::default();
        assert!(work.read("a", ParseOptions::default()).is_some());
        assert!(work.read(&heavy, ParseOptions::default()).is_none());
        assert!(work.read("a", ParseOptions::default()).is_none());
    }
}
