// SPDX-License-Identifier: Apache-2.0
//! Writes blocks in one line each, so that a test shows what it expects.

use ever_pinler_templates_api::{
    Block, Condition, Content, HeadingSize, Line, LinkTo, Piece, Style, TemplateText, WhenEmpty,
};

pub(crate) fn outline(text: &TemplateText) -> Vec<String> {
    text.body.blocks.iter().map(block).collect()
}

fn block(block: &Block) -> String {
    let when = block.when.as_ref().map(condition);
    let when = when.map_or_default(|when| format!("[{when}] "));
    let content = match &block.content {
        Content::Heading { size, line } => {
            let sign = if *size == HeadingSize::Large {
                "#"
            } else {
                "##"
            };
            format!("{sign} {}", words(line))
        }
        Content::Text { line } => words(line),
        Content::Quote { line } => format!("> {}", words(line)),
        Content::List { numbered, items } => {
            let sign = if *numbered { "1." } else { "-" };
            let items: Vec<String> = items.iter().map(words).collect();
            format!("{sign} {}", items.join(" ; "))
        }
        Content::Button { line, to } => format!("({}) -> {}", words(line), link(to)),
        Content::Line => "---".to_owned(),
        Content::Picture { picture, words, to } => {
            let to = to.as_ref().map(|to| format!(" -> {}", link(to)));
            format!("picture {picture} ({words}){}", to.unwrap_or_default())
        }
        Content::Space { height } => format!("space {height}"),
        Content::Columns { columns } => {
            let columns = columns.iter().map(|blocks| {
                let blocks: Vec<String> = blocks.iter().map(self::block).collect();
                blocks.join(" ; ")
            });
            format!("columns {}", columns.collect::<Vec<_>>().join(" || "))
        }
        Content::Personal(place) => format!(
            "personal {} ({}) {}: {}",
            place.place,
            place.about,
            place.sentences,
            words(&place.otherwise)
        ),
    };
    format!("{when}{content}")
}

pub(crate) fn words(line: &Line) -> String {
    line.iter().map(piece).collect()
}

fn piece(piece: &Piece) -> String {
    match piece {
        Piece::Words(words) => styled(&words.text, &words.style),
        Piece::Field(field) => {
            let otherwise = match &field.when_empty {
                None => String::new(),
                Some(WhenEmpty::Say(words)) => format!("|{words}"),
                Some(WhenEmpty::LeaveOut) => "|leave out".to_owned(),
            };
            styled(&format!("{{{}{otherwise}}}", field.field), &field.style)
        }
        Piece::Break => " / ".to_owned(),
        Piece::When {
            condition: when,
            then,
            otherwise,
        } => format!(
            "[{}: {} | {}]",
            condition(when),
            words(then),
            words(otherwise)
        ),
    }
}

fn styled(text: &str, style: &Style) -> String {
    let mut styled = text.to_owned();
    if style.bold {
        styled = format!("<b>{styled}</b>");
    }
    if style.italic {
        styled = format!("<i>{styled}</i>");
    }
    if let Some(to) = &style.link {
        styled = format!("<a {}>{styled}</a>", link(to));
    }
    styled
}

fn link(to: &LinkTo) -> String {
    match to {
        LinkTo::Given(name) => format!("{{{name}}}"),
        LinkTo::Address { address, values } => {
            let values = values.iter();
            let values = values.map(|value| format!(" +{}={{{}}}", value.name, value.field));
            format!("{address}{}", values.collect::<String>())
        }
    }
}

fn condition(condition: &Condition) -> String {
    match condition {
        Condition::Known(field) => field.to_string(),
        Condition::NotKnown(field) => format!("not {field}"),
        Condition::IsYes(field) => format!("yes {field}"),
    }
}
