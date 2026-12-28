// SPDX-License-Identifier: Apache-2.0
//! Formatting that is never closed is written again into every paragraph after it, so a small page can ask for a tree of
//! gigabytes. It is left before that.

use ever_pinler_page_reader::Waits;
use ever_pinler_page_reader::html::Tree;
use peak_alloc::PeakAlloc;

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

/// Twice what a tree may take, in megabytes: it moves when it grows.
const MOST: f32 = 64.0;

fn read(page: &str) -> (Option<Tree>, f32) {
    let before = MEMORY.current_usage_as_mb();
    MEMORY.reset_peak_usage();
    let tree = Tree::read(page, &Waits::from_now());
    (tree, MEMORY.peak_usage_as_mb() - before)
}

#[test]
fn a_page_that_repeats_its_formatting_is_left_before_its_tree_is_large() {
    // Fifty million elements.
    let formatting: Vec<String> = (0..500).map(|number| format!("<b {number}>")).collect();
    let page = format!("<p>{}{}", formatting.concat(), "<p>x".repeat(100_000));
    let (tree, peak) = read(&page);
    assert!(tree.is_none());
    assert!(peak < MOST, "it took {peak} MB");
}

/// A list of a shop with ten thousand products, longer than any page the audit reads.
// The clock stands still: reading ends after a few seconds, and a machine with much to do is slower than that.
#[tokio::test(start_paused = true)]
async fn a_long_page_is_read_whole() {
    let product = "<li class=product id=one><a href=\"/products/one\" title=\"The first product\">\
                   <img src=\"/one.png\" alt=\"The product from the front\"><b>The first</b> \
                   <span class=price>12 euros</span></a></li>\n";
    let page = format!("<ul>{}</ul>", product.repeat(10_000));
    let (tree, peak) = read(&page);
    assert_eq!(tree.map(|tree| tree.named(&["img"]).count()), Some(10_000));
    assert!(peak < MOST, "it took {peak} MB");
}
