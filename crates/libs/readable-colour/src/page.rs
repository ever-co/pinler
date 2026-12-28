// SPDX-License-Identifier: Apache-2.0
//! The colours of a page with one main colour. Whatever the main colour is, everything on the page can be read.

use crate::Colour;

/// The least contrast between a button and the page. One that is closer to it gets a line around it.
pub const SEEN: f64 = 3.0;

const NEARLY_BLACK: Colour = Colour::new(0x1a, 0x1a, 0x1a);
const NEARLY_WHITE: Colour = Colour::new(0xf2, 0xf2, 0xf2);

/// What somebody chose. Everything else follows from it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Chosen {
    /// The colour of buttons and links. Without it they have the colour of the words.
    pub main: Option<Colour>,
    /// The same in the dark. Without it the main colour is taken there too.
    pub main_in_the_dark: Option<Colour>,
    /// Whether a soft tone stands around the page.
    pub is_soft: bool,
}

/// The colours of a page, in the light and in the dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Page {
    /// For whoever reads in the light.
    pub light: Shades,
    /// For whoever reads in the dark.
    pub dark: Shades,
}

/// The colours of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shades {
    /// Around the page.
    pub behind: Colour,
    /// What stands behind the words.
    pub page: Colour,
    /// The words.
    pub words: Colour,
    /// The words of the footer.
    pub quiet: Colour,
    /// A line across the page.
    pub line: Colour,
    /// A link: the main colour, or its nearest shade that can be read.
    pub link: Colour,
    /// A button, which has the main colour itself.
    pub button: Colour,
    /// Around a button. The colour of the button when it can be seen without a line.
    pub edge: Colour,
    /// The words on a button.
    pub label: Colour,
}

impl Page {
    /// The colours that follow from what somebody chose.
    #[must_use]
    pub fn of(chosen: Chosen) -> Self {
        let white = Colour::WHITE;
        let light = Shades {
            behind: if chosen.is_soft {
                Colour::new(0xf3, 0xf4, 0xf5)
            } else {
                white
            },
            words: NEARLY_BLACK,
            quiet: Colour::new(0x5a, 0x5f, 0x66),
            line: Colour::new(0xd9, 0xdc, 0xe0),
            ..Shades::with(chosen.main.unwrap_or(NEARLY_BLACK), white)
        };
        let black = Colour::new(0x12, 0x12, 0x12);
        let page = if chosen.is_soft {
            Colour::new(0x1e, 0x1e, 0x1e)
        } else {
            black
        };
        let main = chosen.main_in_the_dark.or(chosen.main);
        let dark = Shades {
            behind: black,
            words: NEARLY_WHITE,
            quiet: Colour::new(0xa9, 0xae, 0xb4),
            line: Colour::new(0x3c, 0x40, 0x45),
            ..Shades::with(main.unwrap_or(NEARLY_WHITE), page)
        };
        Self { light, dark }
    }
}

impl Shades {
    /// The colours that follow from the main one.
    fn with(main: Colour, page: Colour) -> Self {
        let link = main.nearest_that_reads_on(page);
        let is_seen = main.contrast(page) >= SEEN;
        Self {
            behind: page,
            page,
            words: page.words_on_it(),
            quiet: page.words_on_it(),
            line: link,
            link,
            button: main,
            edge: if is_seen { main } else { link },
            label: main.words_on_it(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WORDS;

    /// Colours from black to white and with every light of a screen.
    fn mains() -> impl Iterator<Item = Option<Colour>> {
        let steps = [0x00, 0x33, 0x80, 0xCC, 0xFF];
        let all = steps.into_iter().flat_map(move |red| {
            let of_red = move |green| steps.map(|blue| Some(Colour::new(red, green, blue)));
            steps.into_iter().flat_map(of_red)
        });
        all.chain([None])
    }

    #[test]
    fn everything_can_be_read_in_both_themes_whatever_the_main_colour_is() {
        for is_soft in [false, true] {
            for main in mains() {
                let page = Page::of(Chosen {
                    main,
                    is_soft,
                    ..Chosen::default()
                });
                for shades in [page.light, page.dark] {
                    for words in [shades.words, shades.quiet, shades.link] {
                        let contrast = words.contrast(shades.page);
                        assert!(contrast >= WORDS, "{words} on {}: {contrast}", shades.page);
                    }
                    for words in [shades.words, shades.quiet] {
                        assert!(
                            words.contrast(shades.behind) >= WORDS,
                            "{words} in the footer"
                        );
                    }
                    assert!(shades.label.contrast(shades.button) >= WORDS);
                    let [button, edge] =
                        [shades.button, shades.edge].map(|one| one.contrast(shades.page));
                    assert!(button.max(edge) >= SEEN, "{main:?} on {}", shades.page);
                }
            }
        }
    }

    #[test]
    fn a_colour_for_the_dark_is_taken_as_it_is() {
        let colour = |text: &str| text.parse::<Colour>().ok();
        let page = Page::of(Chosen {
            main: colour("#0D6DFF"),
            main_in_the_dark: colour("#7FB2FF"),
            is_soft: false,
        });
        assert_eq!(page.light.link.to_string(), "#0D6DFF");
        let dark = [page.dark.link, page.dark.button].map(|one| one.to_string());
        assert_eq!(dark, ["#7FB2FF", "#7FB2FF"]);
    }
}
