// SPDX-License-Identifier: Apache-2.0
//! Heads of tables the crate takes for text.
//!
//! When a line starts with a character that can start another block, the crate tries that block and then takes the line
//! for text, without a look for a table. Such a head has no bar in front, as in `**Plan** | Price` or `id | name`. With
//! a mark before it, it starts like any other text.

use markdown::mdast::Node;

use super::source::{Source, end_of, line_at, start_of};

/// What such a line starts with: a heading, math, code, a line across the page, or what MDX adds.
const STARTS: [char; 9] = ['#', '$', '`', '~', '*', '_', 'e', 'i', '{'];

/// The place of the first such head in a text. A line of dashes or equals signs below the table makes the text a heading
/// for the crate, and one more rule ends the text right behind the head.
pub(super) fn before_head(source: Source<'_>, text: &Node) -> Option<usize> {
    let end = end_of(text).offset;
    let mut at = start_of(text).offset;
    while at < end
        && let Some((_, next)) = source.next_line_ending(at)
        && (next < end || matches!(text, Node::Paragraph(_)))
    {
        let (line, _, _) = line_at(source.from(at));
        let (rule, _, _) = line_at(source.from(next));
        let head = without_margin(line);
        if head.starts_with(STARTS) && is_rule(rule) && cells(head) == cells(without_margin(rule)) {
            return Some(at + line.len() - head.len());
        }
        at = next;
    }
    None
}

/// A line without what it has in front in a list or a quote.
fn without_margin(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>'])
}

/// Whether a line can stand below the head of a table.
pub(super) fn is_rule(line: &str) -> bool {
    let rule = without_margin(line);
    let only_rule = rule.chars().all(|one| "|-: \t".contains(one));
    only_rule && rule.contains('-') && rule.contains(['|', ':'])
}

/// How many cells a row has.
pub(super) fn cells(row: &str) -> usize {
    let mut row = row.trim_matches([' ', '\t']);
    row = row.strip_prefix('|').unwrap_or(row);
    let mut escaped = false;
    let mut bars = 0;
    let mut ends_with_bar = false;
    for character in row.chars() {
        ends_with_bar = character == '|' && !escaped;
        bars += usize::from(ends_with_bar);
        escaped = character == '\\' && !escaped;
    }
    bars + usize::from(!ends_with_bar)
}
