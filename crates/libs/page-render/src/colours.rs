// SPDX-License-Identifier: Apache-2.0
//! The colours of a page. They follow from the colours of the brand as those of its mails do, and beside them stands what
//! only a form needs: the edge of a field, and the colour of an error.

use ever_pinler_readable_colour::{Chosen, Colour, Page, SEEN, Shades};
use ever_pinler_templates_api::{Background, BrandValues, Colour as BrandColour};

/// The colours of one page, light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Colours {
    /// Behind everything.
    pub paper: Colour,
    /// Behind what somebody fills in.
    pub field: Colour,
    /// Words.
    pub ink: Colour,
    /// Words that matter less.
    pub soft: Colour,
    /// The edge of a field.
    pub edge: Colour,
    /// A line across.
    pub line: Colour,
    /// A button.
    pub main: Colour,
    /// Around a button. Its own colour, when it can be seen without a line.
    pub ring: Colour,
    /// The words on a button.
    pub on_main: Colour,
    /// A link.
    pub link: Colour,
    /// What has to be changed.
    pub wrong: Colour,
}

impl Colours {
    /// For whoever reads in the light, and for whoever reads in the dark.
    pub(crate) fn of(brand: &BrandValues) -> [Self; 2] {
        let read = |colour: &Option<BrandColour>| colour.as_ref()?.as_str().parse().ok();
        let page = Page::of(Chosen {
            main: read(&brand.main_colour),
            main_in_the_dark: read(&brand.main_colour_dark),
            is_soft: brand.background == Background::Soft,
        });
        let (edge, wrong) = (Colour::new(0x70, 0x76, 0x7D), Colour::new(0xB3, 0x26, 0x1E));
        let light = Self::with(page.light, edge, wrong);
        let (edge, wrong) = (Colour::new(0x8A, 0x90, 0x97), Colour::new(0xFF, 0xB4, 0xAB));
        [light, Self::with(page.dark, edge, wrong)]
    }

    /// A mail is a sheet on a background. Here the background is the page, and what somebody fills in are the sheets.
    fn with(shades: Shades, edge: Colour, wrong: Colour) -> Self {
        let link = shades.link.nearest_that_reads_on(shades.behind);
        let is_seen = shades.button.contrast(shades.behind) >= SEEN;
        Self {
            paper: shades.behind,
            field: shades.page,
            ink: shades.words,
            soft: shades.quiet,
            edge,
            line: shades.line,
            main: shades.button,
            ring: if is_seen { shades.button } else { link },
            on_main: shades.label,
            link,
            wrong,
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_readable_colour::WORDS;

    use super::*;

    #[test]
    fn every_colour_of_a_brand_can_be_read() {
        let mains = [
            None,
            Some("#7FB2FF"),
            Some("#FFE600"),
            Some("#0D6DFF"),
            Some("#000000"),
            Some("#FFFFFF"),
        ];
        for main in mains {
            for background in [Background::White, Background::Soft] {
                let brand = BrandValues {
                    main_colour: main.map(|main| BrandColour::parse(main).expect("a colour")),
                    background,
                    ..BrandValues::named("Acme".to_owned())
                };
                for colours in Colours::of(&brand) {
                    let words = [
                        (colours.ink, colours.paper),
                        (colours.ink, colours.field),
                        (colours.soft, colours.paper),
                        (colours.link, colours.paper),
                        (colours.wrong, colours.paper),
                        (colours.on_main, colours.main),
                    ];
                    for (one, behind) in words {
                        let contrast = one.contrast(behind);
                        assert!(
                            contrast >= WORDS,
                            "{main:?}: {one} on {behind} is {contrast}"
                        );
                    }
                    for behind in [colours.paper, colours.field] {
                        assert!(
                            colours.edge.contrast(behind) >= SEEN,
                            "the edge on {behind}"
                        );
                    }
                    let button =
                        [colours.main, colours.ring].map(|one| one.contrast(colours.paper));
                    assert!(
                        button[0].max(button[1]) >= SEEN,
                        "{main:?} on {}",
                        colours.paper
                    );
                }
            }
        }
    }
}
