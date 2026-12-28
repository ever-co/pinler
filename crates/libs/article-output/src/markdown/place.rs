// SPDX-License-Identifier: Apache-2.0
//! The last block before a place in a text, and the quotes, list items and notes it stands in.

use markdown::mdast::Node;

use super::columns::{Margin, margin_of};
use super::source::{Source, start_of};
use super::steps::holds_blocks;

/// A block and what it stands in, from the outside in.
pub(super) struct Place<'a> {
    pub(super) block: &'a Node,
    /// The blocks around it that move their text to the right, and how far.
    pub(super) around: Vec<(&'a Node, Margin)>,
}

/// The last block that starts before a byte.
pub(super) fn last_block<'a>(source: Source<'_>, root: &'a Node, before: usize) -> Place<'a> {
    let mut block = root;
    let mut margins: Vec<Margin> = Vec::new();
    let mut blocks = Vec::new();
    loop {
        let children = block.children().map_or(&[][..], Vec::as_slice);
        let count = children.partition_point(|child| start_of(child).offset < before);
        let Some(last) = count.checked_sub(1).and_then(|at| children.get(at)) else {
            break;
        };
        block = last;
        if !holds_blocks(block) {
            break;
        }
        if !matches!(block, Node::List(_)) {
            margins.push(margin_of(source, block, &margins));
            blocks.push(block);
        }
    }
    Place {
        block,
        around: blocks.into_iter().zip(margins).collect(),
    }
}

/// What a line starts with that stays in these blocks.
pub(super) fn line_start<'a>(around: impl Iterator<Item = &'a (&'a Node, Margin)>) -> String {
    let start = around.map(|(_, margin)| match margin {
        Margin::Quote => "> ".to_owned(),
        Margin::Fixed { width, .. } => " ".repeat(*width),
    });
    start.collect()
}
