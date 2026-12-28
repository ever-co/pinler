// SPDX-License-Identifier: Apache-2.0
//! The tree of a page while it is read, which stops growing when it holds as much as the tree of one page may.
//!
//! A page can make its reader write far more than the page is long: formatting that is never closed is written again
//! into every paragraph after it, so a page of 2 MB can ask for gigabytes.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use html5ever::tendril::StrTendril;
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{Attribute, QualName};
use scraper::{Html, HtmlTreeSink, Node};

/// The most bytes the tree of a page may take: about 240,000 elements and texts. A long page a person wrote needs a few
/// megabytes.
const LARGEST_TREE: usize = 32 * 1024 * 1024;
/// What a node takes: itself, and the places of its parent, its siblings and its children.
const NODE: usize = size_of::<Node>() + 5 * size_of::<usize>();

type Handle = <HtmlTreeSink as TreeSink>::Handle;

/// The tree with what it takes.
///
/// The parser cannot be stopped between two of its steps. A full tree therefore takes everything it is given and keeps
/// nothing, until its reader looks whether it is full.
pub(crate) struct Measured {
    tree: HtmlTreeSink,
    /// The bytes of its texts and attributes.
    texts: Cell<usize>,
    /// Elements that stand for all others of their name once the tree is full.
    spares: RefCell<HashMap<QualName, Handle>>,
}

impl Measured {
    pub(crate) fn new() -> Self {
        Self {
            tree: HtmlTreeSink::new(Html::new_document()),
            texts: Cell::new(0),
            spares: RefCell::default(),
        }
    }

    /// Whether the tree holds more than it may. It never holds less again.
    pub(crate) fn is_full(&self) -> bool {
        let nodes = self.tree.0.borrow().tree.values().len();
        nodes * NODE + self.texts.get() > LARGEST_TREE
    }

    fn count(&self, bytes: usize) {
        self.texts.set(self.texts.get() + bytes);
    }

    fn count_attributes(&self, attributes: &[Attribute]) {
        let texts = attributes.iter().map(|one| one.value.len());
        self.count(size_of_val(attributes) + texts.sum::<usize>());
    }

    fn count_text(&self, child: &NodeOrText<Handle>) {
        if let NodeOrText::AppendText(text) = child {
            self.count(text.len());
        }
    }

    fn spare(&self, name: QualName, flags: ElementFlags) -> Handle {
        let mut spares = self.spares.borrow_mut();
        let new = |name: &QualName| self.tree.create_element(name.clone(), Vec::new(), flags);
        *spares.entry(name).or_insert_with_key(new)
    }
}

impl TreeSink for Measured {
    type Output = Html;
    type Handle = Handle;
    type ElemName<'a> = <HtmlTreeSink as TreeSink>::ElemName<'a>;

    fn finish(self) -> Html {
        self.tree.finish()
    }

    fn parse_error(&self, message: Cow<'static, str>) {
        self.tree.parse_error(message);
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.tree.set_quirks_mode(mode);
    }

    fn get_document(&self) -> Handle {
        self.tree.get_document()
    }

    fn same_node(&self, one: &Handle, other: &Handle) -> bool {
        self.tree.same_node(one, other)
    }

    fn elem_name<'a>(&'a self, target: &'a Handle) -> Self::ElemName<'a> {
        self.tree.elem_name(target)
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        flags: ElementFlags,
    ) -> Handle {
        if self.is_full() {
            return self.spare(name, flags);
        }
        self.count_attributes(&attributes);
        self.tree.create_element(name, attributes, flags)
    }

    fn create_comment(&self, text: StrTendril) -> Handle {
        self.count(text.len());
        if self.is_full() {
            return self.get_document();
        }
        self.tree.create_comment(text)
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Handle {
        self.count(target.len() + data.len());
        if self.is_full() {
            return self.get_document();
        }
        self.tree.create_pi(target, data)
    }

    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        self.count(name.len() + public_id.len() + system_id.len());
        if !self.is_full() {
            self.tree
                .append_doctype_to_document(name, public_id, system_id);
        }
    }

    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        self.count_text(&child);
        if !self.is_full() {
            self.tree.append(parent, child);
        }
    }

    fn append_before_sibling(&self, sibling: &Handle, child: NodeOrText<Handle>) {
        self.count_text(&child);
        if !self.is_full() {
            self.tree.append_before_sibling(sibling, child);
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Handle,
        previous: &Handle,
        child: NodeOrText<Handle>,
    ) {
        self.count_text(&child);
        if !self.is_full() {
            self.tree
                .append_based_on_parent_node(element, previous, child);
        }
    }

    fn remove_from_parent(&self, target: &Handle) {
        if !self.is_full() {
            self.tree.remove_from_parent(target);
        }
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        if !self.is_full() {
            self.tree.reparent_children(node, new_parent);
        }
    }

    fn add_attrs_if_missing(&self, target: &Handle, attributes: Vec<Attribute>) {
        self.count_attributes(&attributes);
        if !self.is_full() {
            self.tree.add_attrs_if_missing(target, attributes);
        }
    }

    fn get_template_contents(&self, target: &Handle) -> Handle {
        self.tree.get_template_contents(target)
    }
}
