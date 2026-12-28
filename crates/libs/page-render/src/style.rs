// SPDX-License-Identifier: Apache-2.0
//! The rules of the look, made for one page. They hold numbers, colours and names of fields, and nothing somebody wrote.

use std::collections::BTreeSet;
use std::fmt::Write;

use ever_pinler_form_check::{ChoiceId, Field, FieldId, ShowWhen};
use ever_pinler_templates_api::{Blocks, BrandValues, Content};

use crate::colours::Colours;
use crate::look::Scheme;

const BASE: &str = include_str!("base.css");

/// The rules without the first line of the file. It names the licence, and a page has no comment.
fn shared() -> &'static str {
    BASE.split_once('\n').map_or(BASE, |(_, rules)| rules)
}

/// The rows of faces a project can choose from, by the name its brand kit has for them. Each stands on most devices, so a
/// page loads none.
const FACES: [(&str, &str); 6] = [
    ("arial", "Arial,Helvetica,sans-serif"),
    ("verdana", "Verdana,Geneva,sans-serif"),
    ("tahoma", "Tahoma,Verdana,sans-serif"),
    ("trebuchet", "\"Trebuchet MS\",Tahoma,sans-serif"),
    ("georgia", "Georgia,\"Times New Roman\",serif"),
    ("times", "\"Times New Roman\",Times,serif"),
];

/// The face of the device.
const USUAL_FACE: &str = "system-ui,-apple-system,\"Segoe UI\",Roboto,\"Noto Sans\",sans-serif";

/// The rules of every page of a brand.
pub(crate) fn base(brand: &BrandValues, scheme: Scheme) -> String {
    let mut css = String::with_capacity(BASE.len() + 1024);
    let face = brand.face.as_deref();
    let face = FACES.iter().find(|(name, _)| Some(*name) == face);
    let face = face.map_or(USUAL_FACE, |(_, row)| row);
    let [light, dark] = Colours::of(brand);
    let (first, word) = match scheme {
        Scheme::Device => (light, "light dark"),
        Scheme::Light => (light, "light"),
        Scheme::Dark => (dark, "dark"),
    };
    let _ = write!(
        css,
        ":root{{color-scheme:{word};--face:{face};{}}}",
        variables(&first)
    );
    if scheme == Scheme::Device {
        let dark = variables(&dark);
        let _ = write!(css, "@media (prefers-color-scheme:dark){{:root{{{dark}}}}}");
    }
    css.push_str(shared());
    css
}

fn variables(colours: &Colours) -> String {
    let Colours {
        paper,
        field,
        ink,
        soft,
        edge,
        line,
        main,
        ring,
        on_main,
        link,
        wrong,
    } = colours;
    format!(
        "--paper:{paper};--field:{field};--ink:{ink};--soft:{soft};--edge:{edge};--line:{line};--main:{main};--ring:{ring};\
         --on-main:{on_main};--link:{link};--wrong:{wrong}"
    )
}

/// The heights of the empty spaces of these texts. An element can have no look of its own, because the page forbids it.
pub(crate) fn spaces<'a>(texts: impl Iterator<Item = &'a Blocks>) -> String {
    let mut heights = BTreeSet::new();
    for text in texts {
        find_heights(&text.blocks, &mut heights);
    }
    let mut css = String::new();
    for height in heights {
        let _ = write!(css, ".space-{height}{{height:{height}px}}");
    }
    css
}

fn find_heights(blocks: &[ever_pinler_templates_api::Block], heights: &mut BTreeSet<u8>) {
    for block in blocks {
        match &block.content {
            Content::Space { height } => {
                heights.insert(*height);
            }
            Content::Columns { columns } => {
                for column in columns {
                    find_heights(column, heights);
                }
            }
            _ => {}
        }
    }
}

/// Hides each field until the choice it depends on is taken. The server decides the same way, so a browser that knows no
/// `:has()` shows all of them with a line that says when they count.
pub(crate) fn show_when(fields: &[Field]) -> String {
    let mut css = String::new();
    for field in fields {
        for when in chain(fields, field) {
            let id = of_input(&when.field, when.choice.as_ref().map(ChoiceId::as_str));
            let own = &field.id;
            let _ = write!(
                css,
                "form:not(:has(#{id}:checked)) #w-{own}{{display:none}}"
            );
        }
    }
    if css.is_empty() {
        return css;
    }
    format!("@supports selector(:has(*)){{{css}}}")
}

/// What a field depends on, and what that depends on in turn: a choice nobody sees any more does not count.
fn chain<'a>(fields: &'a [Field], field: &'a Field) -> Vec<&'a ShowWhen> {
    let mut chain = Vec::new();
    let mut now = field;
    // A field depends on one before it, so the row ends. The count holds for a list nobody checked.
    while let Some(when) = &now.show_when
        && chain.len() < fields.len()
    {
        chain.push(when);
        let Some(before) = fields.iter().find(|one| one.id == when.field) else {
            break;
        };
        now = before;
    }
    chain
}

/// The name of an input on the page: of a field, or of one of its choices.
pub(crate) fn of_input(field: &FieldId, choice: Option<&str>) -> String {
    match choice {
        Some(choice) => format!("f-{field}--{choice}"),
        None => format!("f-{field}"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_field_hides_with_everything_it_depends_on() {
        let choices = json!([{ "id": "yes", "label": {} }]);
        let fields: Vec<Field> = serde_json::from_value(json!([
            { "id": "come", "kind": "yes-no" },
            { "id": "food", "kind": "choose-one", "choices": choices, "show_when": { "field": "come" } },
            { "id": "what", "kind": "short-text", "show_when": { "field": "food", "choice": "yes" } },
        ]))
        .expect("fields");
        let css = show_when(&fields);
        let expected = [
            "form:not(:has(#f-come:checked)) #w-food{display:none}",
            "form:not(:has(#f-food--yes:checked)) #w-what{display:none}",
            "form:not(:has(#f-come:checked)) #w-what{display:none}",
        ];
        assert_eq!(
            css,
            format!("@supports selector(:has(*)){{{}}}", expected.concat())
        );
        assert_eq!(show_when(&fields[..1]), "");
    }

    #[test]
    fn a_face_nobody_knows_is_that_of_the_device() {
        let mut brand = BrandValues::named("Acme".to_owned());
        brand.face = Some("x}body{display:none".to_owned());
        let css = base(&brand, Scheme::Light);
        assert!(
            css.starts_with(":root{color-scheme:light;--face:system-ui,"),
            "{css}"
        );
        assert!(!css.contains("x}body") && !css.contains("prefers-color-scheme"));
        brand.face = Some("georgia".to_owned());
        assert!(base(&brand, Scheme::Device).contains("--face:Georgia,"));
    }
}
