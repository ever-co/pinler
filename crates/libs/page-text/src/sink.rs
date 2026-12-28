// SPDX-License-Identifier: Apache-2.0
//! Fills a [`Page`] with what the parser finds.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use html5ever::interface::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tokenizer::TokenizerOpts;
use html5ever::{Attribute, ParseOpts, QualName, local_name, ns, parse_document};

use crate::page::{Content, NodeId, Page};

/// How much of a page is read at a time, in bytes.
const PIECE: usize = 1024;
/// A tag takes the time of the elements it stands in, and one tag can open many. A browser stops at 512 elements inside
/// each other, and no page a person wrote comes near these numbers.
const DEEPEST: usize = 1_000;
const MOST_NODES: usize = 200_000;

impl Page {
    /// Reads a page as a browser that runs scripts does. A page that is built to take forever ends early.
    pub(crate) fn read(html: &str) -> Self {
        let options = ParseOpts {
            tokenizer: TokenizerOpts {
                // The parser drops a byte order mark behind every script too, where it is a space of the text.
                discard_bom: false,
                ..TokenizerOpts::default()
            },
            ..ParseOpts::default()
        };
        let mut parser = parse_document(Sink::new(), options);
        let mut rest = html;
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(rest.floor_char_boundary(PIECE));
            parser.process(StrTendril::from(piece));
            rest = after;
            if parser.tokenizer.sink.sink.is_full() {
                break;
            }
        }
        parser.finish()
    }
}

/// The handle of a node carries its name, because the parser asks for it all the time.
#[derive(Clone)]
struct Handle {
    node: NodeId,
    name: Rc<QualName>,
}

struct Sink {
    page: RefCell<Page>,
    no_name: Rc<QualName>,
}

impl Sink {
    fn new() -> Self {
        Self {
            page: RefCell::new(Page::empty()),
            no_name: Rc::new(QualName::new(None, ns!(), local_name!(""))),
        }
    }

    fn is_full(&self) -> bool {
        let page = self.page.borrow();
        page.size() > MOST_NODES || page.newest_depth() > DEEPEST
    }

    fn without_name(&self, node: NodeId) -> Handle {
        Handle {
            node,
            name: Rc::clone(&self.no_name),
        }
    }

    fn other(&self) -> Handle {
        self.without_name(self.page.borrow_mut().add(Content::Other))
    }
}

impl TreeSink for Sink {
    type Handle = Handle;
    type Output = Page;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Page {
        self.page.into_inner()
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> Handle {
        self.without_name(Page::ROOT)
    }

    fn elem_name<'a>(&'a self, target: &'a Handle) -> &'a QualName {
        &target.name
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        flags: ElementFlags,
    ) -> Handle {
        let name = Rc::new(name);
        let mut page = self.page.borrow_mut();
        let node = page.add(Content::Element(Rc::clone(&name), attributes));
        if flags.template {
            let inside = page.add(Content::Other);
            page.append(node, inside);
        }
        Handle { node, name }
    }

    fn create_comment(&self, _: StrTendril) -> Handle {
        self.other()
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> Handle {
        self.other()
    }

    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        let mut page = self.page.borrow_mut();
        match child {
            NodeOrText::AppendNode(child) => page.append(parent.node, child.node),
            NodeOrText::AppendText(text) => page.append_text(parent.node, text),
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Handle,
        previous_element: &Handle,
        child: NodeOrText<Handle>,
    ) {
        let has_parent = self.page.borrow().parent(element.node).is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous_element, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &Handle) -> Handle {
        let inside = self.page.borrow().first_child(target.node);
        self.without_name(inside.unwrap_or(target.node))
    }

    fn same_node(&self, left: &Handle, right: &Handle) -> bool {
        left.node == right.node
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Handle, child: NodeOrText<Handle>) {
        let mut page = self.page.borrow_mut();
        match child {
            NodeOrText::AppendNode(child) => page.insert_before(sibling.node, child.node),
            NodeOrText::AppendText(text) => page.insert_text_before(sibling.node, text),
        }
    }

    fn add_attrs_if_missing(&self, target: &Handle, attributes: Vec<Attribute>) {
        let mut page = self.page.borrow_mut();
        page.add_missing_attributes(target.node, attributes);
    }

    fn remove_from_parent(&self, target: &Handle) {
        self.page.borrow_mut().detach(target.node);
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        let mut page = self.page.borrow_mut();
        while let Some(child) = page.first_child(node.node) {
            page.append(new_parent.node, child);
        }
    }
}
