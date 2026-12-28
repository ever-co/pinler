// SPDX-License-Identifier: Apache-2.0
//! The lines that begin with `:::` become the blocks Markdown has no sign for.

use super::reading::{blocks, wrong};

const PICTURE: &str = "01890c5a-7d2e-7b1c-9f00-000000000001";

#[test]
fn each_line_becomes_its_block() {
    let body = format!(
        "::: button https://example.com/start | Start **now**\n\
         ::: button https://example.com/?a=1&name={{{{ contact.first_name }}}}#top | - {{{{ contact.first_name }}}}\n\
         ::: button {{{{ links.confirm }}}} | Yes \\| no\n\
         :::: button mailto:help@example.com |\n\
         ::: picture {PICTURE}\n\
         ::: picture {PICTURE} | Two people \\| a dog{{{{ \" \" }}}}\n\
         ::: picture {PICTURE} | | https://example.com\n\
         Words before\n  ::: space 24\n- and behind"
    );
    let expected = [
        "(Start <b>now</b>) -> https://example.com/start",
        "(- {contact.first_name}) -> https://example.com/?a=1#top +name={contact.first_name}",
        "(Yes | no) -> {links.confirm}",
    ];
    let body_without = body.replace(":::: button mailto:help@example.com |\n", "");
    let found = blocks(&body_without);
    assert_eq!(found[..3], expected);
    let rest = [
        format!("picture {PICTURE} ()"),
        format!("picture {PICTURE} (Two people | a dog )"),
        format!("picture {PICTURE} () -> https://example.com"),
        "Words before".to_owned(),
        "space 24".to_owned(),
        "- and behind".to_owned(),
    ];
    assert_eq!(found[3..], rest);
    // A button nobody named is only right while somebody still writes.
    assert_eq!(wrong(&body), ["body.lines.4: must not be empty"]);
}

#[test]
fn columns_hold_blocks_and_conditions() {
    let body = "::: columns\n## Left\n\nWords\n::: space 8\n::: next\n\n{% if contact.first_name %}\n- one\n- two\n{% else %}\n---\n{% endif %}\n\n::: end\n\nAfter";
    let expected = [
        "columns ## Left ; Words ; space 8 || [contact.first_name] - one ; two ; [not contact.first_name] ---",
        "After",
    ];
    assert_eq!(blocks(body), expected);
    let around = "{% if membership.late %}\n::: columns\nOne\n::: next\n{% if a.one %}\n{% if a.two %}\nTwo\n{% endif %}\n{% endif %}\n::: next\nThree\n::: end\n{% endif %}";
    let expected = "[membership.late] columns One || [a.one] [a.two: Two | ] || Three";
    assert_eq!(blocks(around), [expected]);
}

#[test]
fn a_place_for_one_person_holds_what_stands_there_otherwise() {
    let body = "::: personal opening | why this fits \\| or not | 2\nWe build boats\nfor **lakes**.\n::: end\n\n::: personal closing | a wish | 1\n{% if contact.first_name %}Bye {{ contact.first_name }}{% else %}Bye{% endif %}\n::: end";
    let expected = [
        "personal opening (why this fits | or not) 2: We build boats / for <b>lakes</b>.",
        "personal closing (a wish) 1: [contact.first_name: Bye {contact.first_name} | Bye]",
    ];
    assert_eq!(blocks(body), expected);
}

#[test]
fn what_is_wrong_with_such_a_line_names_the_line() {
    let word = "begins with ::: and nothing known here follows. Write button, picture, space, columns, next, personal or end behind it.";
    let button = "must say where its button leads and what stands on it, as in ::: button https://example.com/start | Start now";
    let picture = "must name its picture and say what it shows, as in ::: picture 01890c5a-7d2e-7b1c-9f00-000000000001 | Two people at a counter";
    let space = "must say how many pixels high its space is, as in ::: space 24";
    let personal = "must name its place, what the sentences are about and how many there are at most, as in ::: personal opening | why this fits their work | 2";
    let only = "must have what shows only sometimes between {% if field %} and {% endif %}";
    let plain = "must have plain words there, without a field";
    let next = "has ::: next without a ::: columns before it that it belongs to";
    let end = "has ::: end without a ::: columns or ::: personal before it that it belongs to";
    let one = "must have one paragraph between ::: personal and ::: end";
    let open = "opens ::: columns and does not end it with ::: end";
    let table = [
        (":::", word),
        ("::: video 3", word),
        ("::: columns 3", word),
        ("::: only when contact.plan", only),
        ("::: button https://example.com", button),
        ("::: button https://example.com \\| Start", button),
        ("::: picture beach | A beach", picture),
        (
            "::: picture 01890c5a-7d2e-7b1c-9f00-000000000001 | A beach | https://example.com | more",
            picture,
        ),
        (
            "::: picture 01890c5a-7d2e-7b1c-9f00-000000000001 | {{ contact.first_name }}",
            plain,
        ),
        ("::: space", space),
        ("::: space high", space),
        ("::: space 300", space),
        ("::: personal opening | their work", personal),
        (
            "::: personal opening | {% if a.b %}one{% endif %} | 2",
            plain,
        ),
        ("::: next", next),
        ("::: end", end),
        (
            "::: personal opening | their work | 2\nOne\n::: next\n::: end",
            next,
        ),
        (
            "::: personal opening | their work | 2\nOne\n\nTwo\n::: end",
            one,
        ),
        ("::: personal opening | their work | 2\n# One\n::: end", one),
        ("::: columns\nOne\n::: next\nTwo", open),
        (
            "{% if a.b %}\n::: columns\nOne\n{% endif %}\n::: next\nTwo",
            open,
        ),
        (
            "::: columns\nOne\n{% if a.b %}\n::: next\n{% endif %}\nTwo\n::: end",
            next,
        ),
        (
            "::: columns\nOne\n{% if a.b %}\n::: end\n{% endif %}\n\nTwo",
            end,
        ),
    ];
    for (body, sentence) in table {
        let found = wrong(&format!("First\n\n{body}"));
        let at = |line: &String| {
            let (_, found) = line.split_once(": ").unwrap_or_default();
            found == sentence
        };
        assert!(found.iter().any(at), "{body}: {found:?}");
        assert!(found[0].starts_with("body.lines."), "{found:?}");
    }
    let lines = wrong("First\n\n::: columns\nOne\n::: next\n\nTwo<br>\n\n::: wrong\n::: end");
    let html = "body.lines.7: holds HTML. Take it out, or use a block.";
    assert_eq!(lines, [html.to_owned(), format!("body.lines.9: {word}")]);
}

/// The places of blocks in columns are named by their lines as well.
#[test]
fn a_block_in_a_column_is_refused_by_its_line() {
    let body = "::: columns\nOne\n::: next\n[a](http://example.com) b\n\n::: columns\nTwo\n::: next\nThree\n::: end\n::: end\n\n::: space 3";
    let expected = [
        "body.lines.4: must be a link that starts with https:// or mailto:",
        "body.lines.6: must have no columns inside a column",
        "body.lines.13: must be 4 to 96 pixels high",
    ];
    assert_eq!(wrong(body), expected);
}
