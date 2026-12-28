// SPDX-License-Identifier: Apache-2.0
//! A page as a tree of its elements and texts.

use std::rc::Rc;

use html5ever::tendril::StrTendril;
use html5ever::{Attribute, QualName};

/// Where a node stands in [`Page`].
pub(crate) type NodeId = usize;

/// Says of a node that it and all it holds are left out.
pub(crate) type LeftOut = fn(&Page, NodeId) -> bool;

/// The elements a reader sees on lines of their own.
const BLOCKS: [&str; 36] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "caption",
    "dd",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// What a node is.
#[derive(Debug, Default)]
pub(crate) enum Content {
    /// The page itself, the inside of a template, or a comment.
    #[default]
    Other,
    Text(StrTendril),
    Element(Rc<QualName>, Vec<Attribute>),
}

#[derive(Debug, Default)]
struct Node {
    content: Content,
    parent: Option<NodeId>,
    previous: Option<NodeId>,
    next: Option<NodeId>,
    first: Option<NodeId>,
    last: Option<NodeId>,
}

/// The tree of a page. The first node is the page itself.
#[derive(Debug)]
pub(crate) struct Page {
    nodes: Vec<Node>,
}

/// Making the tree.
impl Page {
    pub(crate) const ROOT: NodeId = 0;

    pub(crate) fn empty() -> Self {
        Self {
            nodes: vec![Node::default()],
        }
    }

    pub(crate) fn size(&self) -> usize {
        self.nodes.len()
    }

    /// How many nodes the newest one stands in.
    pub(crate) fn newest_depth(&self) -> usize {
        self.parents(self.nodes.len() - 1).count()
    }

    pub(crate) fn add(&mut self, content: Content) -> NodeId {
        self.nodes.push(Node {
            content,
            ..Node::default()
        });
        self.nodes.len() - 1
    }

    /// Puts a node at the end of another one.
    pub(crate) fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        let last = self.nodes[parent].last.replace(child);
        match last {
            Some(last) => self.nodes[last].next = Some(child),
            None => self.nodes[parent].first = Some(child),
        }
        let node = &mut self.nodes[child];
        node.parent = Some(parent);
        node.previous = last;
    }

    /// Puts a node in front of another one.
    pub(crate) fn insert_before(&mut self, sibling: NodeId, child: NodeId) {
        self.detach(child);
        let parent = self.nodes[sibling].parent;
        let previous = self.nodes[sibling].previous.replace(child);
        match (previous, parent) {
            (Some(previous), _) => self.nodes[previous].next = Some(child),
            (None, Some(parent)) => self.nodes[parent].first = Some(child),
            (None, None) => {}
        }
        let node = &mut self.nodes[child];
        node.parent = parent;
        node.previous = previous;
        node.next = Some(sibling);
    }

    /// Takes a node with all it holds out of the tree.
    pub(crate) fn detach(&mut self, node: NodeId) {
        let parent = self.nodes[node].parent.take();
        let previous = self.nodes[node].previous.take();
        let next = self.nodes[node].next.take();
        match (previous, parent) {
            (Some(previous), _) => self.nodes[previous].next = next,
            (None, Some(parent)) => self.nodes[parent].first = next,
            (None, None) => {}
        }
        match (next, parent) {
            (Some(next), _) => self.nodes[next].previous = previous,
            (None, Some(parent)) => self.nodes[parent].last = previous,
            (None, None) => {}
        }
    }

    pub(crate) fn append_text(&mut self, parent: NodeId, text: StrTendril) {
        let last = self.nodes[parent].last;
        if let Some(text) = self.not_joined(last, text) {
            let node = self.add(Content::Text(text));
            self.append(parent, node);
        }
    }

    pub(crate) fn insert_text_before(&mut self, sibling: NodeId, text: StrTendril) {
        let previous = self.nodes[sibling].previous;
        if let Some(text) = self.not_joined(previous, text) {
            let node = self.add(Content::Text(text));
            self.insert_before(sibling, node);
        }
    }

    /// Adds a text to the one before it. Gives it back when there is none.
    fn not_joined(&mut self, before: Option<NodeId>, text: StrTendril) -> Option<StrTendril> {
        if let Some(Content::Text(before)) = before.map(|node| &mut self.nodes[node].content) {
            before.push_tendril(&text);
            return None;
        }
        Some(text)
    }

    /// Gives an element the attributes it does not have yet.
    pub(crate) fn add_missing_attributes(&mut self, node: NodeId, more: Vec<Attribute>) {
        let Content::Element(_, attributes) = &mut self.nodes[node].content else {
            return;
        };
        for attribute in more {
            let is_known = attributes.iter().any(|known| known.name == attribute.name);
            if !is_known {
                attributes.push(attribute);
            }
        }
    }
}

/// Reading the tree.
impl Page {
    pub(crate) fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.nodes[node].parent
    }

    pub(crate) fn first_child(&self, node: NodeId) -> Option<NodeId> {
        self.nodes[node].first
    }

    fn parents(&self, node: NodeId) -> impl Iterator<Item = NodeId> {
        std::iter::successors(self.parent(node), |node| self.parent(*node))
    }

    /// The name of an element, in lower case.
    fn name(&self, node: NodeId) -> Option<&str> {
        match &self.nodes[node].content {
            Content::Element(name, _) => Some(&name.local),
            _ => None,
        }
    }

    pub(crate) fn is_one_of(&self, node: NodeId, names: &[&str]) -> bool {
        self.name(node).is_some_and(|name| names.contains(&name))
    }

    /// Whether a node stands in an element with one of these names.
    pub(crate) fn is_inside(&self, node: NodeId, names: &[&str]) -> bool {
        self.parents(node)
            .any(|parent| self.is_one_of(parent, names))
    }

    /// The value of an attribute. `xlink:href` counts as `href`, and the last one wins.
    pub(crate) fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        let Content::Element(_, attributes) = &self.nodes[node].content else {
            return None;
        };
        let found = attributes
            .iter()
            .rfind(|known| *known.name.local == *name)?;
        Some(&found.value)
    }

    /// The elements of this name, in the order of the page.
    pub(crate) fn named(&self, name: &str, left_out: LeftOut) -> impl Iterator<Item = NodeId> {
        self.elements(Self::ROOT, left_out)
            .filter(move |node| self.name(*node) == Some(name))
    }

    /// The elements inside a node, in the order of the page.
    pub(crate) fn elements(&self, node: NodeId, left_out: LeftOut) -> impl Iterator<Item = NodeId> {
        self.walk(node, left_out).filter_map(|step| match step {
            Step::Into(node) => self.name(node).map(|_| node),
            Step::OutOf(_) => None,
        })
    }

    /// The text inside a node as it stands in the page.
    pub(crate) fn text(&self, node: NodeId, left_out: LeftOut) -> String {
        let mut text = String::new();
        for step in self.walk(node, left_out) {
            if let Step::Into(node) = step {
                text.push_str(self.words(node));
            }
        }
        text
    }

    /// The text of the body with a line end behind each block and for each break, so the texts of two blocks never run
    /// together, as they do on a page with no space between its tags.
    pub(crate) fn body_text(&self, left_out: LeftOut) -> String {
        let mut text = String::new();
        let Some(body) = self.named("body", nothing).next() else {
            return text;
        };
        for step in self.walk(body, left_out) {
            match step {
                Step::Into(node) => text.push_str(self.words(node)),
                Step::OutOf(node) if self.ends_line(node) => text.push('\n'),
                Step::OutOf(_) => {}
            }
        }
        text
    }

    fn ends_line(&self, node: NodeId) -> bool {
        self.is_one_of(node, &["br"]) || self.is_one_of(node, &BLOCKS)
    }

    fn words(&self, node: NodeId) -> &str {
        match &self.nodes[node].content {
            Content::Text(text) => text,
            _ => "",
        }
    }

    fn walk(&self, root: NodeId, left_out: LeftOut) -> Walk<'_> {
        let mut walk = Walk {
            page: self,
            root,
            left_out,
            next: None,
        };
        walk.next = walk.first_shown(self.first_child(root), root);
        walk
    }
}

/// Leaves nothing out.
pub(crate) fn nothing(_: &Page, _: NodeId) -> bool {
    false
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Into(NodeId),
    OutOf(NodeId),
}

/// Goes through all a node holds, in the order of the page. It needs no memory for the depth, so no page is too deep.
struct Walk<'a> {
    page: &'a Page,
    root: NodeId,
    left_out: LeftOut,
    next: Option<Step>,
}

impl Walk<'_> {
    /// Into the first of these siblings that is shown, or out of their parent.
    fn first_shown(&self, first: Option<NodeId>, parent: NodeId) -> Option<Step> {
        let mut siblings = std::iter::successors(first, |node| self.page.nodes[*node].next);
        let shown = siblings.find(|node| !(self.left_out)(self.page, *node));
        match shown {
            Some(node) => Some(Step::Into(node)),
            None if parent == self.root => None,
            None => Some(Step::OutOf(parent)),
        }
    }

    fn after(&self, step: Step) -> Option<Step> {
        match step {
            Step::Into(node) => self.first_shown(self.page.first_child(node), node),
            Step::OutOf(node) => {
                self.first_shown(self.page.nodes[node].next, self.page.parent(node)?)
            }
        }
    }
}

impl Iterator for Walk<'_> {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        let step = self.next?;
        self.next = self.after(step);
        Some(step)
    }
}
