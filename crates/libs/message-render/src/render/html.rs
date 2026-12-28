// SPDX-License-Identifier: Apache-2.0
//! The page, made for mail programs: tables, and the style of each thing written on it. Programs that know which theme a
//! reader chose get the dark colours from a rule in the head, the others show the light ones.

use ever_pinler_readable_colour::{Colour, Shades};
use ever_pinler_templates_api::{BrandValues, GoesTo, HeadingSize, Part, PictureId};

use super::look::Look;
use super::{Links, Parts, ends_with_a_line};
use crate::direction::is_from_the_right;
use crate::filled::{Filled, FilledBlock, FilledLine, FilledPiece};
use crate::mail::{MailParts, Picture, Theme};

/// How wide a mail is at most, and how much of it stays empty at each side, in pixels.
const WIDTH: u32 = 600;
const SIDE: u32 = 24;
/// Between two columns.
const GAP: u32 = 16;
/// The largest a logo is shown.
const LOGO: (u32, u32) = (200, 80);

const TABLE: &str = "<table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\"";

/// How words are set: their size and the height of a line, both in pixels.
#[derive(Clone, Copy)]
struct Set {
    size: u8,
    height: u8,
    is_bold: bool,
}

const TEXT: Set = Set {
    size: 16,
    height: 24,
    is_bold: false,
};
const LABEL: Set = Set {
    is_bold: true,
    ..TEXT
};
const FOOTER: Set = Set {
    size: 13,
    height: 20,
    is_bold: false,
};
const LARGE: Set = Set {
    size: 28,
    height: 36,
    is_bold: true,
};
const SMALL: Set = Set {
    size: 20,
    height: 28,
    is_bold: true,
};

/// What stands in a line, for the links in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinksLook {
    Coloured,
    Quiet,
    /// The whole line is one link already.
    None,
}

/// A page while it is written.
pub(crate) struct Page<'a> {
    mail: &'a MailParts,
    look: &'a Look,
    /// The colours that are written on each thing.
    shades: &'a Shades,
    /// One theme for everybody. Without it the reader's screen decides.
    theme: Option<Theme>,
    links: &'a mut Links,
    /// Where a line begins and ends in this language.
    start: &'static str,
    end: &'static str,
    parts: Parts,
}

/// The whole page.
pub(crate) fn put_together(
    mut page: Page<'_>,
    filled: &Filled,
    footer: &[FilledLine],
) -> Vec<Part> {
    page.begin(filled);
    page.logo();
    page.blocks(&filled.blocks, WIDTH - 2 * SIDE);
    page.footer(footer, ends_with_a_line(&filled.blocks));
    page.put("</table>\n</td></tr></table>\n</td></tr></table>\n</body>\n</html>\n");
    page.parts.all()
}

impl<'a> Page<'a> {
    pub(crate) fn new(
        mail: &'a MailParts,
        look: &'a Look,
        theme: Option<Theme>,
        links: &'a mut Links,
    ) -> Self {
        let (start, end) = if is_from_the_right(mail.language.as_ref()) {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let shades = match theme {
            Some(Theme::Dark) => &look.dark,
            Some(Theme::Light) | None => &look.light,
        };
        Self {
            mail,
            look,
            shades,
            theme,
            links,
            start,
            end,
            parts: Parts::default(),
        }
    }

    fn put(&mut self, html: &str) {
        self.parts.put(html);
    }

    fn begin(&mut self, filled: &Filled) {
        let language = self.mail.language.as_ref();
        let language = language.map(|one| format!(" lang=\"{}\"", escaped(one.as_str())));
        let direction = if self.start == "right" { "rtl" } else { "ltr" };
        let themes = match self.theme {
            None => "light dark",
            Some(Theme::Light) => "light only",
            Some(Theme::Dark) => "dark only",
        };
        let Shades { behind, page, .. } = *self.shades;
        let (language, title) = (language.unwrap_or_default(), escaped(&filled.subject));
        self.put(&format!(
            "<!DOCTYPE html>\n<html{language} dir=\"{direction}\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
             <meta name=\"format-detection\" content=\"telephone=no,date=no,address=no,email=no,url=no\">\n\
             <meta name=\"color-scheme\" content=\"{themes}\">\n\
             <meta name=\"supported-color-schemes\" content=\"{themes}\">\n\
             <title>{title}</title>\n<style>\n:root{{color-scheme:{themes}}}\n\
             @media (max-width:480px){{.column{{display:block!important;width:100%!important;padding:0!important}}}}\n"
        ));
        if self.theme.is_none() {
            self.put(&in_the_dark(&self.look.dark));
        }
        self.put(&format!(
            "</style>\n</head>\n<body class=\"behind\" style=\"margin:0;padding:0;background-color:{behind}\">\n"
        ));
        if !filled.preview.is_empty() {
            let preview = escaped(&filled.preview);
            self.put(&format!(
                "<div style=\"display:none;max-height:0;overflow:hidden;font-size:1px;line-height:1px\">{preview}</div>\n"
            ));
        }
        self.put(&format!(
            "{TABLE} width=\"100%\" class=\"behind\" bgcolor=\"{behind}\" style=\"background-color:{behind}\">\
             <tr><td align=\"center\" style=\"padding:{SIDE}px 0\">\n\
             {TABLE} width=\"{WIDTH}\" class=\"page\" bgcolor=\"{page}\" \
             style=\"width:100%;max-width:{WIDTH}px;background-color:{page}\">\
             <tr><td align=\"{start}\" style=\"padding:{SIDE}px {SIDE}px 8px\">\n{TABLE} width=\"100%\">\n",
            start = self.start,
        ));
    }

    /// The logo, if there is one. Without one for the dark it stands on a light plate there.
    fn logo(&mut self) {
        let BrandValues {
            name,
            logo,
            logo_dark,
            ..
        } = &self.mail.brand;
        let in_the_light = logo.and_then(|id| self.picture(id));
        let in_the_dark = logo_dark.and_then(|id| self.picture(id));
        let shown = |theme| match theme {
            Some(Theme::Dark) => in_the_dark.or(in_the_light),
            _ => in_the_light.or(in_the_dark),
        };
        let Some(first) = shown(self.theme) else {
            return;
        };
        let has_two = in_the_light.is_some() && in_the_dark.is_some();
        let with = |picture: &Picture, class: &str, display: &str| {
            let size = fit(picture, LOGO);
            image(picture, name, size, class, display)
        };
        let images = match (self.theme, in_the_dark) {
            (None, Some(second)) if has_two => [
                with(first, " class=\"light\"", "block"),
                with(second, " class=\"dark\"", "none"),
            ]
            .concat(),
            _ => with(first, "", "block"),
        };
        let is_plate = in_the_dark.is_none();
        let plate = match self.theme {
            Some(Theme::Dark) if is_plate => {
                ";background-color:#FFFFFF;padding:8px;border-radius:6px"
            }
            _ => "",
        };
        let class = if is_plate { " class=\"plate\"" } else { "" };
        self.row("0 0 24px", |page| {
            page.put(&format!(
                "{TABLE}><tr><td{class} style=\"font-size:0;line-height:0{plate}\">{images}</td></tr></table>"
            ));
        });
    }

    fn picture(&self, id: PictureId) -> Option<&'a Picture> {
        self.mail.pictures.get(&id)
    }

    fn row(&mut self, padding: &str, inside: impl FnOnce(&mut Self)) {
        self.put(&format!("<tr><td style=\"padding:{padding}\">"));
        inside(self);
        self.put("</td></tr>\n");
    }

    fn blocks(&mut self, blocks: &[FilledBlock], room: u32) {
        for block in blocks {
            self.block(block, room);
        }
    }

    fn block(&mut self, block: &FilledBlock, room: u32) {
        match block {
            FilledBlock::Heading { size, line } => {
                let (tag, set) = match size {
                    HeadingSize::Large => ("h1", LARGE),
                    HeadingSize::Small => ("h2", SMALL),
                };
                self.row("8px 0 12px", |page| page.words_in(tag, line, set, "0"));
            }
            FilledBlock::Text(line) => {
                self.row("0 0 16px", |page| page.words_in("p", line, TEXT, "0"));
            }
            FilledBlock::Quote(line) => self.row("0 0 16px", |page| page.quote(line)),
            FilledBlock::List { numbered, items } => {
                self.row("0 0 8px", |page| page.list(*numbered, items));
            }
            FilledBlock::Button { line, to } => {
                self.row("4px 0 20px", |page| page.button(line, to));
            }
            FilledBlock::Picture { picture, words, to } => {
                let Some(picture) = self.picture(*picture) else {
                    return;
                };
                self.row("0 0 16px", |page| {
                    if let Some(to) = to {
                        page.begin_link(to, "");
                    }
                    page.put(&image(picture, words, fit(picture, (room, u32::MAX)), "", "block"));
                    if to.is_some() {
                        page.put("</a>");
                    }
                });
            }
            FilledBlock::Line => self.row("8px 0 24px", Self::line_across),
            FilledBlock::Space(height) => self.put(&format!(
                "<tr><td height=\"{height}\" style=\"height:{height}px;font-size:0;line-height:0\">&nbsp;</td></tr>\n"
            )),
            FilledBlock::Columns(columns) => {
                self.row("0", |page| page.columns(columns, room));
            }
        }
    }

    fn words_in(&mut self, tag: &str, line: &FilledLine, set: Set, margin: &str) {
        let style = self.set(set, self.shades.words);
        self.put(&format!(
            "<{tag} class=\"words\" style=\"margin:{margin};{style}\">"
        ));
        self.line(line, LinksLook::Coloured);
        self.put(&format!("</{tag}>"));
    }

    fn quote(&mut self, line: &FilledLine) {
        let style = self.set(TEXT, self.shades.words);
        let (start, colour) = (self.start, self.shades.line);
        self.put(&format!(
            "<blockquote class=\"words line\" style=\"margin:0;padding-{start}:16px;\
             border:0 solid {colour};border-{start}-width:3px;{style}\">"
        ));
        self.line(line, LinksLook::Coloured);
        self.put("</blockquote>");
    }

    fn list(&mut self, is_numbered: bool, items: &[FilledLine]) {
        let tag = if is_numbered { "ol" } else { "ul" };
        let style = self.set(TEXT, self.shades.words);
        let start = self.start;
        self.put(&format!(
            "<{tag} class=\"words\" style=\"margin:0;padding:0;padding-{start}:24px;{style}\">"
        ));
        for item in items {
            self.put("<li style=\"margin:0 0 8px\">");
            self.line(item, LinksLook::Coloured);
            self.put("</li>");
        }
        self.put(&format!("</{tag}>"));
    }

    fn button(&mut self, line: &FilledLine, to: &GoesTo) {
        let Shades {
            button,
            edge,
            label,
            ..
        } = *self.shades;
        self.put(&format!(
            "{TABLE}><tr><td class=\"button\" bgcolor=\"{button}\" \
             style=\"background-color:{button};border:1px solid {edge};border-radius:6px\">"
        ));
        let style = self.set(LABEL, label);
        let style = format!("display:inline-block;padding:11px 20px;text-decoration:none;{style}");
        self.begin_link(to, &format!(" class=\"label\" style=\"{style}\""));
        self.line(line, LinksLook::None);
        self.put("</a></td></tr></table>");
    }

    fn line_across(&mut self) {
        let colour = self.shades.line;
        self.put(&format!(
            "{TABLE} width=\"100%\"><tr><td class=\"line\" \
             style=\"border:0 solid {colour};border-top-width:1px;font-size:0;line-height:0\">&nbsp;</td></tr></table>"
        ));
    }

    fn columns(&mut self, columns: &[Vec<FilledBlock>], room: u32) {
        let count = u32::try_from(columns.len()).unwrap_or(1).max(1);
        let each = room.saturating_sub(GAP * (count - 1)) / count;
        let (width, end) = (100 / count, self.end);
        self.put(&format!("{TABLE} width=\"100%\"><tr>\n"));
        for (index, column) in (1..).zip(columns) {
            let gap = if index < count { GAP } else { 0 };
            self.put(&format!(
                "<td class=\"column\" width=\"{width}%\" valign=\"top\" \
                 style=\"width:{width}%;vertical-align:top;padding-{end}:{gap}px\">{TABLE} width=\"100%\">\n"
            ));
            self.blocks(column, each);
            self.put("</table></td>\n");
        }
        self.put("</tr></table>");
    }

    fn footer(&mut self, lines: &[FilledLine], is_below_a_line: bool) {
        if !lines.is_empty() && !is_below_a_line {
            self.row("16px 0 16px", Self::line_across);
        }
        let style = self.set(FOOTER, self.shades.quiet);
        for line in lines {
            self.row("0 0 8px", |page| {
                page.put(&format!("<p class=\"quiet\" style=\"margin:0;{style}\">"));
                page.line(line, LinksLook::Quiet);
                page.put("</p>");
            });
        }
    }

    /// The pieces of a line. Those beside each other that lead to the same page are one link.
    fn line(&mut self, line: &FilledLine, links: LinksLook) {
        let mut open: Option<&GoesTo> = None;
        for piece in line {
            let FilledPiece::Words {
                text,
                bold,
                italic,
                link,
                is_apart,
                ..
            } = piece
            else {
                self.put("<br>");
                continue;
            };
            let leads_to = link.as_ref().filter(|_| links != LinksLook::None);
            if leads_to != open {
                if open.is_some() {
                    self.put("</a>");
                }
                if let Some(to) = leads_to {
                    self.begin_link(to, &self.look_of(links));
                }
                open = leads_to;
            }
            let tags = [(*bold, "strong"), (*italic, "em"), (*is_apart, "bdi")];
            for (_, tag) in tags.iter().filter(|(is_on, _)| *is_on) {
                self.put(&format!("<{tag}>"));
            }
            self.put(&escaped(text));
            for (_, tag) in tags.iter().rev().filter(|(is_on, _)| *is_on) {
                self.put(&format!("</{tag}>"));
            }
        }
        if open.is_some() {
            self.put("</a>");
        }
    }

    fn look_of(&self, links: LinksLook) -> String {
        let (class, colour) = if links == LinksLook::Quiet {
            ("quiet", self.shades.quiet)
        } else {
            ("link", self.shades.link)
        };
        format!(" class=\"{class}\" style=\"color:{colour};text-decoration:underline\"")
    }

    fn begin_link(&mut self, to: &GoesTo, look: &str) {
        self.put("<a href=\"");
        self.parts.link(self.links.number(to));
        self.put(&format!("\"{look}>"));
    }

    fn set(&self, set: Set, colour: Colour) -> String {
        let Set {
            size,
            height,
            is_bold,
        } = set;
        let weight = if is_bold { "bold" } else { "normal" };
        let face = &self.look.face;
        format!(
            "font-family:{face};font-size:{size}px;line-height:{height}px;font-weight:{weight};color:{colour}"
        )
    }
}

/// The colours of the dark, for a program that knows what the reader chose. They win over the ones written on each thing.
fn in_the_dark(shades: &Shades) -> String {
    let Shades {
        behind,
        page,
        words,
        quiet,
        line,
        link,
        button,
        edge,
        label,
    } = shades;
    format!(
        "@media (prefers-color-scheme:dark){{\n\
         .behind{{background-color:{behind}!important}}\n\
         .page{{background-color:{page}!important}}\n\
         .words{{color:{words}!important}}\n\
         .quiet{{color:{quiet}!important}}\n\
         .line{{border-color:{line}!important}}\n\
         .link{{color:{link}!important}}\n\
         .button{{background-color:{button}!important;border-color:{edge}!important}}\n\
         .label{{color:{label}!important}}\n\
         .light{{display:none!important}}\n\
         .dark{{display:block!important}}\n\
         .plate{{background-color:#FFFFFF!important;padding:8px!important;border-radius:6px}}\n\
         }}\n"
    )
}

fn image(picture: &Picture, words: &str, size: (u32, u32), class: &str, display: &str) -> String {
    let (address, words, (width, height)) = (escaped(&picture.address), escaped(words), size);
    format!(
        "<img{class} src=\"{address}\" alt=\"{words}\" width=\"{width}\" height=\"{height}\" \
         style=\"display:{display};max-width:100%;height:auto;border:0\">"
    )
}

/// How large a picture is shown where there is this much room. It keeps its form and is never made larger.
fn fit(picture: &Picture, (most_wide, most_high): (u32, u32)) -> (u32, u32) {
    let (width, height) = (
        u64::from(picture.width.max(1)),
        u64::from(picture.height.max(1)),
    );
    let (wide, high) = (
        width.min(u64::from(most_wide)),
        height.min(u64::from(most_high)),
    );
    let size = if wide * height <= high * width {
        (wide, height * wide / width)
    } else {
        (width * high / height, high)
    };
    let whole = |length: u64| u32::try_from(length).unwrap_or(u32::MAX).max(1);
    (whole(size.0), whole(size.1))
}

/// Words that stand between tags or in an attribute.
fn escaped(words: &str) -> String {
    let mut safe = String::with_capacity(words.len());
    for letter in words.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            other => safe.push(other),
        }
    }
    safe
}

#[cfg(test)]
mod tests {
    use ever_pinler_approvals_api::Fingerprint;

    use super::*;

    #[test]
    fn a_picture_keeps_its_form_and_is_never_made_larger() {
        let bytes = Fingerprint::parse("a".repeat(64)).expect("a fingerprint");
        let shown = |width, height, room| {
            let address = String::new();
            let picture = Picture {
                address,
                bytes: bytes.clone(),
                width,
                height,
            };
            fit(&picture, room)
        };
        assert_eq!(shown(1200, 600, (552, u32::MAX)), (552, 276));
        assert_eq!(shown(100, 50, (552, u32::MAX)), (100, 50));
        assert_eq!(shown(400, 400, LOGO), (80, 80));
        assert_eq!(shown(1000, 100, LOGO), (200, 20));
        assert_eq!(shown(5000, 1, LOGO), (200, 1));
        assert_eq!(shown(0, 0, LOGO), (1, 1));
        assert_eq!(shown(u32::MAX, u32::MAX, LOGO), (80, 80));
    }
}
