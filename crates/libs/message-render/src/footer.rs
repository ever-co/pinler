// SPDX-License-Identifier: Apache-2.0
//! The lines below a text: why somebody gets it, how it stops, and who stands behind it.

use std::fmt;

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_templates_api::{
    BrandValues, Condition, Field, FieldName, FooterLink, Line, LinkTo, Piece, Style, WAY_OUT,
    WHERE_FROM, Words,
};

/// The address the mail goes to.
const ADDRESS: FieldName = FieldName::from_static("contact.email");
/// The list somebody joined.
const AUDIENCE: FieldName = FieldName::from_static("audience.name");
/// The legal name and the postal address of whoever writes. Both come from the brand kit, and a mail that has to name them
/// does not go out without them.
const LEGAL_NAME: FieldName = FieldName::from_static("sender.legal_name");
const POSTAL_ADDRESS: FieldName = FieldName::from_static("sender.postal_address");
/// Where the address of somebody who joined nothing comes from.
const SOURCE: FieldName = FieldName::from_static(WHERE_FROM);
const LEAVE: FieldName = FieldName::from_static(WAY_OUT);

/// The sentences in one language, and in one way to speak to somebody.
///
/// `{name}`, `{legal_name}`, `{postal_address}`, `{address}` and `{audience}` are the places of what differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterWords {
    /// Who stands behind the mail.
    pub who: String,
    /// The same when readers know another name.
    pub who_with_name: String,
    /// Why somebody gets a mail that they caused.
    pub why_service: String,
    /// Why somebody gets what goes to a list.
    pub why_marketing: String,
    /// What stands on the link that leaves the list.
    pub way_out: String,
    /// How somebody who joined nothing says stop.
    pub write_back: String,
    /// What stands on the link behind that sentence.
    pub way_out_of_letters: String,
}

/// A sentence with a place that nobody fills, such as `{owner}`, or with a brace that is no place. Readers would see it as it
/// stands, so no text goes out with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownPlace {
    /// The sentence.
    pub sentence: String,
}

impl fmt::Display for UnknownPlace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { sentence } = self;
        write!(
            formatter,
            "a sentence of the footer has a place that nobody fills: {sentence}"
        )
    }
}

impl std::error::Error for UnknownPlace {}

/// The lines below a text that is sent for this purpose. `about_a_membership` is for a service mail about a list somebody
/// is on: it has the way out as well.
///
/// They are part of the text, with places for the values of each person. Mail to a list and letters name who writes, so
/// they lack a field until the kit has a legal name and a postal address.
pub fn footer(
    words: &FooterWords,
    purpose: PurposeKind,
    about_a_membership: bool,
    brand: &BrandValues,
) -> Result<Vec<Line>, UnknownPlace> {
    let mut lines = Vec::new();
    let way_out = |label: &str| {
        let has_a_place = label.contains(['{', '}']);
        (!has_a_place)
            .then(|| link(label, LinkTo::Given(LEAVE)))
            .ok_or_else(|| unknown_in(label))
    };
    match purpose {
        PurposeKind::Service => {
            // It is shown only to somebody whose address the caller gave.
            lines.push(vec![Piece::When {
                condition: Condition::Known(ADDRESS),
                then: with_values(&words.why_service, brand)?,
                otherwise: Line::new(),
            }]);
            if about_a_membership {
                lines.push(vec![way_out(&words.way_out)?]);
            }
        }
        PurposeKind::Marketing => {
            lines.push(with_values(&words.why_marketing, brand)?);
            lines.push(vec![way_out(&words.way_out)?]);
        }
        PurposeKind::Outreach => {
            lines.push(vec![field(SOURCE)]);
            let mut stop = with_values(&words.write_back, brand)?;
            stop.push(plain(" "));
            stop.push(way_out(&words.way_out_of_letters)?);
            lines.push(stop);
        }
        PurposeKind::Reply => {}
    }
    let has_to_say_who = matches!(purpose, PurposeKind::Marketing | PurposeKind::Outreach);
    lines.push(who(words, brand, has_to_say_who)?);
    let own = [&brand.legal_line, &brand.footer_line]
        .into_iter()
        .flatten();
    lines.extend(own.map(|line| vec![plain(&in_one_line(line))]));
    lines.push(links(&brand.footer_links));
    lines.retain(|line| !line.is_empty());
    Ok(lines)
}

fn unknown_in(sentence: &str) -> UnknownPlace {
    let sentence = sentence.to_owned();
    UnknownPlace { sentence }
}

fn who(words: &FooterWords, brand: &BrandValues, has_to: bool) -> Result<Line, UnknownPlace> {
    let is_whole = brand.legal_name.is_some() && brand.postal_address.is_some();
    if !is_whole && !has_to {
        let known = brand.legal_name.as_ref().unwrap_or(&brand.name);
        let known = [Some(known), brand.postal_address.as_ref()];
        let known: Vec<String> = known
            .into_iter()
            .flatten()
            .map(|one| in_one_line(one))
            .collect();
        return Ok(vec![plain(&known.join(", "))]);
    }
    let is_known_by_it = brand
        .legal_name
        .as_ref()
        .is_none_or(|legal| legal.to_lowercase() == brand.name.to_lowercase());
    let sentence = if is_known_by_it {
        &words.who
    } else {
        &words.who_with_name
    };
    with_values(sentence, brand)
}

/// The links of the kit, in one line.
fn links(links: &[FooterLink]) -> Line {
    let mut line = Line::new();
    for FooterLink { word, address } in links {
        if !line.is_empty() {
            line.push(plain(" · "));
        }
        let to = LinkTo::Address {
            address: address.clone(),
            values: Vec::new(),
        };
        line.push(link(word, to));
    }
    line
}

/// The sentence with what the kit says, and with a field in the place of what each person has. What the kit says is never
/// read as a place.
fn with_values(sentence: &str, brand: &BrandValues) -> Result<Line, UnknownPlace> {
    let from_the_kit = |value: Option<&String>, else_field| match value {
        Some(value) => plain(&in_one_line(value)),
        None => field(else_field),
    };
    let mut line = Line::new();
    let mut rest = sentence;
    while let Some((before, behind)) = rest.split_once('{') {
        let Some((place, after)) = behind.split_once('}') else {
            return Err(unknown_in(sentence));
        };
        let value = match place {
            "name" => plain(&in_one_line(&brand.name)),
            "legal_name" => from_the_kit(brand.legal_name.as_ref(), LEGAL_NAME),
            "postal_address" => from_the_kit(brand.postal_address.as_ref(), POSTAL_ADDRESS),
            "address" => field(ADDRESS),
            "audience" => field(AUDIENCE),
            _ => return Err(unknown_in(sentence)),
        };
        if before.contains('}') {
            return Err(unknown_in(sentence));
        }
        line.extend([plain(before), value]);
        rest = after;
    }
    if rest.contains('}') {
        return Err(unknown_in(sentence));
    }
    line.push(plain(rest));
    line.retain(|piece| !matches!(piece, Piece::Words(words) if words.text.is_empty()));
    Ok(line)
}

/// An address is written in several lines, and the footer has one for it.
fn in_one_line(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join(", ")
}

fn plain(text: &str) -> Piece {
    Piece::Words(Words {
        text: text.to_owned(),
        style: Style::default(),
    })
}

fn link(text: &str, to: LinkTo) -> Piece {
    Piece::Words(Words {
        text: text.to_owned(),
        style: Style {
            link: Some(to),
            ..Style::default()
        },
    })
}

const fn field(field: FieldName) -> Piece {
    Piece::Field(Field {
        field,
        when_empty: None,
        style: Style {
            bold: false,
            italic: false,
            link: None,
        },
    })
}
