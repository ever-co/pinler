// SPDX-License-Identifier: Apache-2.0
//! The colours and the face of a page. Whatever a kit says, all of it can be read, in the light and in the dark.

use ever_pinler_readable_colour::{Chosen, Page, Shades};
use ever_pinler_templates_api::{Background, BrandValues, Colour};

/// How every mail of a brand looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Look {
    /// The faces, as a style names them.
    pub(super) face: String,
    pub(super) light: Shades,
    pub(super) dark: Shades,
}

impl Look {
    pub(crate) fn of(brand: &BrandValues, faces: &[String]) -> Self {
        let read = |colour: &Option<Colour>| colour.as_ref()?.as_str().parse().ok();
        let Page { light, dark } = Page::of(Chosen {
            main: read(&brand.main_colour),
            main_in_the_dark: read(&brand.main_colour_dark),
            is_soft: brand.background == Background::Soft,
        });
        Self {
            face: in_a_style(faces),
            light,
            dark,
        }
    }
}

/// The faces with a quote around each name of several words. A name with any other sign is left out, so none ends the style.
fn in_a_style(faces: &[String]) -> String {
    let is_name = |face: &&String| {
        let is_letter =
            |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, ' ' | '-');
        !face.is_empty() && face.chars().all(is_letter)
    };
    let written = faces.iter().filter(is_name).map(|face| {
        if face.contains(' ') {
            ["'", face, "'"].concat()
        } else {
            face.clone()
        }
    });
    let written: Vec<String> = written.collect();
    if written.is_empty() {
        "sans-serif".to_owned()
    } else {
        written.join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_has_the_colours_of_its_brand() {
        let colour = |text| Some(Colour::parse(text).expect("a colour"));
        let brand = BrandValues {
            main_colour: colour("#7FB2FF"),
            main_colour_dark: colour("#B0CFFF"),
            background: Background::Soft,
            ..BrandValues::named("Slotwise".to_owned())
        };
        let look = Look::of(&brand, &[]);
        assert_eq!(look.light.button.to_string(), "#7FB2FF");
        assert_eq!(look.light.link.to_string(), "#0D6DFF", "it can be read");
        assert_eq!(look.dark.link.to_string(), "#B0CFFF");
        assert_ne!(look.light.behind, look.light.page, "a soft tone");
    }

    #[test]
    fn a_face_never_ends_its_style() {
        let faces = [
            "Trebuchet MS",
            "Tahoma",
            "x;color:red",
            "",
            "a\"b",
            "sans-serif",
        ];
        let faces = faces.map(str::to_owned);
        assert_eq!(in_a_style(&faces), "'Trebuchet MS',Tahoma,sans-serif");
        assert_eq!(in_a_style(&[]), "sans-serif");
    }
}
