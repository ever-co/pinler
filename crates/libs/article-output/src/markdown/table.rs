// SPDX-License-Identifier: Apache-2.0
//! Writes a table.

use markdown::mdast::{AlignKind, Node, Table};

use super::blocks::Page;
use super::source::end_of;

fn alignment(kind: AlignKind) -> &'static str {
    match kind {
        AlignKind::None => "",
        AlignKind::Left => " align=\"left\"",
        AlignKind::Right => " align=\"right\"",
        AlignKind::Center => " align=\"center\"",
    }
}

impl<'a> Page<'a> {
    pub(super) fn table(&mut self, table: &'a Table) {
        self.writer.new_line_if_needed();
        self.writer.markup("<table>");
        if let Some((head, body)) = table.children.split_first() {
            self.writer.new_line_if_needed();
            self.writer.markup("<thead>");
            self.row(head, &table.align, "th");
            let below = self.table_line_ending(end_of(head).offset);
            self.writer.new_line_if_needed();
            self.writer.markup("</thead>");
            if !body.is_empty() {
                // The line of dashes under the head writes nothing, but its line end counts.
                self.table_line_ending(below);
                self.body(body, &table.align);
            }
        }
        self.writer.drops_endings = false;
        self.writer.new_line_if_needed();
        self.writer.markup("</table>");
    }

    fn body(&mut self, rows: &'a [Node], align: &[AlignKind]) {
        self.writer.markup("<tbody>");
        for (index, row) in rows.iter().enumerate() {
            self.row(row, align, "td");
            if index + 1 < rows.len() {
                self.table_line_ending(end_of(row).offset);
            }
        }
        self.writer.new_line_if_needed();
        self.writer.markup("</tbody>");
    }

    /// Takes over the next line end, and gives the byte behind it.
    fn table_line_ending(&mut self, offset: usize) -> usize {
        let Some((ending, behind)) = self.source.next_line_ending(offset) else {
            return offset;
        };
        self.writer.source_ending(ending);
        behind
    }

    /// A row has a cell for each column of the head: missing ones are added, those beyond them are left out.
    fn row(&mut self, row: &'a Node, align: &[AlignKind], tag: &str) {
        self.writer.new_line_if_needed();
        self.writer.markup("<tr>");
        let cells = row.children().map_or(&[][..], Vec::as_slice);
        for (index, cell) in cells.iter().enumerate() {
            let content = cell.children().map_or(&[][..], Vec::as_slice);
            let Some(kind) = align.get(index) else {
                // Written aside all the same, because a note it refers to counts.
                self.writer.set_aside();
                self.phrasing(content);
                self.writer.part();
                continue;
            };
            self.writer.new_line_if_needed();
            self.writer.markup(&format!("<{tag}{}>", alignment(*kind)));
            self.phrasing(content);
            self.writer.markup(&format!("</{tag}>"));
        }
        for kind in align.iter().skip(cells.len()) {
            self.writer.new_line_if_needed();
            self.writer
                .markup(&format!("<td{}></td>", alignment(*kind)));
        }
        self.writer.new_line_if_needed();
        self.writer.markup("</tr>");
    }
}
