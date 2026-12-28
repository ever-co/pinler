// SPDX-License-Identifier: Apache-2.0
//! What is taken from the tree of a page.

use ever_pinler_page_reader::Waits;
use ever_pinler_page_reader::html::{Tree, full_text, has_text, own_text};

fn read(page: &str) -> Tree {
    Tree::read(page, &Waits::from_now()).expect("a tree")
}

#[test]
fn the_titles_of_a_page_are_not_those_of_its_drawings() {
    let tree = read("<title>Salon</title><svg><title>Icon</title></svg><title>Prices</title>");
    let titles: Vec<String> = tree.titles().map(full_text).collect();
    assert_eq!(titles, ["Salon", "Prices"]);
    assert_eq!(tree.named(&["title"]).count(), 3);
}

/// Each heading around a text holds it, as it would if each were read by itself.
#[test]
fn headings_with_a_text_are_counted_one_inside_the_other() {
    for (page, count) in [
        ("<h1>One</h1><h1> \u{a0}\n</h1><h1><b>Two</b></h1>", 2),
        ("<h1><div><h1><div>Deep", 2),
        ("<h1>Out<div><h1><div></div></h1></div></h1>", 1),
        ("<h2>None</h2>", 0),
    ] {
        let tree = read(page);
        assert_eq!(tree.with_text("h1"), count, "{page}");
        let one_by_one = tree.named(&["h1"]).filter(|heading| has_text(*heading));
        assert_eq!(one_by_one.count(), count, "{page}");
    }
}

#[test]
fn the_text_of_an_element_itself_leaves_out_what_stands_deeper() {
    let tree = read("<svg><script>[1]<script>[2]</script></script></svg>");
    let texts: Vec<String> = tree.named(&["script"]).map(own_text).collect();
    assert_eq!(texts, ["[1]", "[2]"]);
}

#[tokio::test]
async fn a_page_is_read_for_what_somebody_takes_of_it() {
    let page = "<title>Salon</title>".to_owned();
    let title = Tree::read_for(page, |tree| {
        tree.titles().map(full_text).collect::<String>()
    });
    assert_eq!(title.await.as_deref(), Some("Salon"));
}
