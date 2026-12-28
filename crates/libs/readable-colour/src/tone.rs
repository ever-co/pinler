// SPDX-License-Identifier: Apache-2.0
//! A colour as hue, strength and lightness, so that it can get lighter and darker and stay the same colour to the eye.

use crate::Colour;

/// Three lights that differ by less than this look grey. Such a colour stays grey: the hue that is left in it would
/// come out strong in another shade.
const LOOKS_GREY: u8 = 8;

/// The parts of a colour.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tone {
    /// From 0 to 6: red, yellow, green, turquoise, blue, violet and red again.
    hue: f64,
    /// From 0 for a grey to 1.
    strength: f64,
    /// From 0 for black to 1 for white.
    lightness: f64,
}

impl Tone {
    pub(crate) fn of(colour: Colour) -> Self {
        let Colour { red, green, blue } = colour;
        let most = red.max(green).max(blue);
        let least = red.min(green).min(blue);
        let lightness = (f64::from(most) + f64::from(least)) / 510.0;
        if most - least < LOOKS_GREY {
            return Self {
                hue: 0.0,
                strength: 0.0,
                lightness,
            };
        }
        let width = f64::from(most - least);
        let between = |one: u8, two: u8| (f64::from(one) - f64::from(two)) / width;
        let hue = if most == red {
            between(green, blue).rem_euclid(6.0)
        } else if most == green {
            between(blue, red) + 2.0
        } else {
            between(red, green) + 4.0
        };
        Self {
            hue,
            strength: width / 255.0 / room(lightness),
            lightness,
        }
    }

    /// The colour with another lightness, at the ends black and white.
    pub(crate) fn lighter_by(self, by: f64) -> Colour {
        let lightness = (self.lightness + by).clamp(0.0, 1.0);
        let strong = room(lightness) * self.strength;
        let weak = strong * (1.0 - (self.hue % 2.0 - 1.0).abs());
        let (red, green, blue) = match self.hue {
            hue if hue < 1.0 => (strong, weak, 0.0),
            hue if hue < 2.0 => (weak, strong, 0.0),
            hue if hue < 3.0 => (0.0, strong, weak),
            hue if hue < 4.0 => (0.0, weak, strong),
            hue if hue < 5.0 => (weak, 0.0, strong),
            _ => (strong, 0.0, weak),
        };
        let rest = lightness - strong / 2.0;
        Colour::new(light(red + rest), light(green + rest), light(blue + rest))
    }
}

/// How far apart the lights of a colour of this lightness can be: nothing for black and white, all for the middle.
fn room(lightness: f64) -> f64 {
    1.0 - (2.0 * lightness - 1.0).abs()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is a whole number, and one outside of 0 to 255 becomes the nearest end"
)]
fn light(part: f64) -> u8 {
    (part * 255.0).round() as u8
}
