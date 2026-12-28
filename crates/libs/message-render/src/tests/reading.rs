// SPDX-License-Identifier: Apache-2.0
//! Markdown becomes the blocks its signs say, and whatever has no block is refused with its line.

use std::fmt::Write as _;

use ever_pinler_core::problem::Problem;
use ever_pinler_templates_api::{MARKDOWN_LENGTH, MARKDOWN_LINE_LENGTH, TemplateText, Written};

use super::outline::{outline, words};
use crate::{Parts, read};

fn written(body: &str) -> Written {
    Written::Markdown {
        subject: "Hello".to_owned(),
        preview: String::new(),
        body: body.to_owned(),
    }
}

fn read_body(body: &str, parts: &Parts) -> Result<TemplateText, Problem> {
    read(&written(body), parts)
}

pub(crate) fn blocks(body: &str) -> Vec<String> {
    let text = read_body(body, &Parts::new()).expect("blocks");
    outline(&text)
}

/// Each place that is wrong, with its sentence.
fn wrong_with(body: &str, parts: &Parts) -> Vec<String> {
    let refused = read_body(body, parts).expect_err("refused");
    assert_eq!(&*refused.message, "Check the template.");
    let errors = refused.errors.into_iter();
    errors
        .map(|error| format!("{}: {}", error.path, error.message))
        .collect()
}

pub(crate) fn wrong(body: &str) -> Vec<String> {
    wrong_with(body, &Parts::new())
}

#[test]
fn a_text_becomes_the_blocks_its_signs_say() {
    let body = "# Boats\n\n## Small ones\n\nFor **you** and *me*, in the\nhall. [See](https://example.com/a) it.\n\n\
                - one\n- **two**\n\n1. first\n2. second\n\n> It never leaked.\n>\n> Not once.\n\n\
                [Start](https://example.com/start)\n\nOver\n---\nand out \\*";
    let expected = [
        "# Boats",
        "## Small ones",
        "For <b>you</b> and <i>me</i>, in the / hall. <a https://example.com/a>See</a> it.",
        "- one ; <b>two</b>",
        "1. first ; second",
        "> It never leaked.",
        "> Not once.",
        "(Start) -> https://example.com/start",
        "Over",
        "---",
        "and out *",
    ];
    assert_eq!(blocks(body), expected);
    assert_eq!(blocks(&body.replace('\n', "\r\n")), expected);
}

#[test]
fn a_condition_inside_a_paragraph_stays_in_it() {
    let hello = "{% if contact.first_name %}Hi {{ contact.first_name }},{% else %}Hi,{% endif %}\n\nHow are you?";
    let expected = [
        "[contact.first_name: Hi {contact.first_name}, | Hi,]",
        "How are you?",
    ];
    assert_eq!(blocks(hello), expected);
    let inner = "You came{% if membership.site %} from **{{ membership.site }}{% if membership.month %} in {{ membership.month }}{% endif %}**{% endif %}.";
    let expected = "You came[membership.site:  from <b>{membership.site}</b>[membership.month: <b> in </b><b>{membership.month}</b> | ] | ].";
    assert_eq!(blocks(inner), [expected]);
}

#[test]
fn a_condition_around_paragraphs_stands_at_each_block() {
    let one = "Before.\n\n{% if membership.late %}Late.\n\n- a list\n\n{% endif %}After.";
    let expected = [
        "Before.",
        "[membership.late] Late.",
        "[membership.late] - a list",
        "After.",
    ];
    assert_eq!(blocks(one), expected);
    let own_lines =
        "{% if not membership.late %}\n# In time\n{% else %}\n# Late\n{% endif %}\nAfter.";
    let expected = [
        "[not membership.late] # In time",
        "[membership.late] # Late",
        "After.",
    ];
    assert_eq!(blocks(own_lines), expected);
}

#[test]
fn a_condition_right_before_the_sign_of_a_block_is_refused() {
    let sentence = "has a condition right before the sign of a list, a heading, a quote, a line across or a line with :::. \
                    Put an empty line before and after the condition.";
    for (body, line) in [
        ("- one\n{% if a.b %}- two\n{% endif %}- three", 2),
        ("{% if a.b %}# Title\n{% endif %}Text", 1),
        ("{% if a.b %}Hi.\n{% endif %}- one", 2),
        (
            "Hi.\n{% if a.b %}{% if a.c %}> Yes.{% endif %}{% endif %}",
            2,
        ),
        ("Hi.\n{% if a.b %}you{% else %}1. one{% endif %}", 2),
        ("> {% if a.b %}- one{% endif %} more", 1),
        ("Hi\n{% if a.b %}* * *\n{% endif %}you", 2),
        ("Hi\n{% if a.b %}::: space 24\n{% endif %}you", 2),
    ] {
        let expected = format!("body.lines.{line}: {sentence}");
        assert_eq!(wrong(body), [expected], "{body}");
    }
    for (body, expected) in [
        (
            "Boats{% if a.b %} - and more{% endif %}",
            "Boats[a.b:  - and more | ]",
        ),
        (
            "{{ a.c }}{% if a.b %}- and more{% endif %}",
            "{a.c}[a.b: - and more | ]",
        ),
        (
            "{% if a.b %}Hi{% endif %}- and more",
            "[a.b: Hi | ]- and more",
        ),
        (
            "{% if a.b %}#1 of all{% endif %} boats",
            "[a.b: #1 of all | ] boats",
        ),
        ("- {% if a.b %}one{% endif %} more", "- [a.b: one | ] more"),
    ] {
        assert_eq!(blocks(body), [expected], "{body}");
    }
}

#[test]
fn a_block_with_more_than_one_condition_has_the_others_around_its_words() {
    let three = "{% if a.one %}One.\n\n{% elif a.two is yes %}- Two\n\n{% else %}[Three](https://example.com)\n\n{% endif %}";
    let expected = [
        "[a.one] One.",
        "[not a.one] - [yes a.two: Two | ]",
        "[not a.one] ([yes a.two:  | Three]) -> https://example.com",
    ];
    assert_eq!(blocks(three), expected);
    let not_yes = "{% if a.two is yes %}\n{% else %}\nNo.\n{% endif %}";
    assert_eq!(blocks(not_yes), ["[yes a.two:  | No.]"]);
    let line = "{% if a.one %}\n{% if a.two %}\n---\n{% endif %}\n{% endif %}";
    let sentence = "body.lines.3: must have at most one condition around a line across";
    assert_eq!(wrong(line), [sentence]);
}

#[test]
fn a_value_stands_in_the_query_of_a_link_and_nowhere_else_in_it() {
    let body = "See [it](https://example.com/a?b=1&for={{ contact.first_name }}&c=2#top) or [that]({{ links.confirm }}).";
    let expected = "See <a https://example.com/a?b=1&c=2#top +for={contact.first_name}>it</a> or <a {links.confirm}>that</a>.";
    assert_eq!(blocks(body), [expected]);
    let sentence =
        "body.lines.1: must have a value of its link in the query, as in ?plan={{ contact.plan }}";
    for address in [
        "https://{{ contact.site }}/a",
        "https://example.com/{{ contact.site }}",
        "https://example.com/?a={{ contact.site }}b",
        "https://example.com/?{{ contact.site }}=b",
        "https://example.com/?a=b#{{ contact.site }}",
        "{{ contact.site }}/a",
        "{{ contact.site | default(\"https://example.com\") }}",
        "https://example.com/?a={{ \"b\" }}",
    ] {
        assert_eq!(wrong(&format!("[it]({address})")), [sentence], "{address}");
    }
}

#[test]
fn whatever_has_no_block_is_refused_with_its_line() {
    let table = [
        ("a <b>b</b>", "holds HTML. Take it out, or use a block."),
        (
            "<div>\nb\n</div>",
            "holds HTML. Take it out, or use a block.",
        ),
        ("a `b` c", "holds code. Take it out."),
        ("```\na\n```", "holds code. Take it out."),
        (
            "| a | b |\n|---|---|\n| c | d |",
            "holds a table. Take it out, or use columns.",
        ),
        (
            "> a | b\n> :-: | -",
            "holds a table. Take it out, or use columns.",
        ),
        (
            "![a](https://example.com/a.png)",
            "holds a picture. Take it out, and use a block for it.",
        ),
        ("a[^1]\n\n[^1]: b", "holds a footnote. Take it out."),
        (
            "[a][b]\n\n[b]: https://example.com",
            "holds a link by its name. Write its address behind it.",
        ),
        ("- a\n  - b", "holds a list inside a list. Take it out."),
        (
            "- a\n\n  b",
            "must have one paragraph in each item of its list",
        ),
        ("3. a\n4. b", "must begin to count its list at 1"),
        ("> - a", "must have only paragraphs in its quote"),
        (
            "[a](https://example.com \"b\") c",
            "must have no title at its link",
        ),
        (
            "[a](http://example.com) c",
            "must be a link that starts with https:// or mailto:",
        ),
        (
            "[a](javascript:alert) c",
            "must be a link that starts with https:// or mailto:",
        ),
    ];
    for (body, sentence) in table {
        let found = wrong(&format!("Fine.\n\nFine too.\n\n{body}"));
        let expected = format!("body.lines.5: {sentence}");
        assert_eq!(found.first(), Some(&expected), "{body}: {found:?}");
    }
    let both = wrong("a <b>\n\n{% if a.b %}\n\nfine\n\n`c`\n\n{% endif %}");
    let lines: Vec<&str> = both
        .iter()
        .filter_map(|one| one.split(':').next())
        .collect();
    assert_eq!(lines, ["body.lines.1", "body.lines.7"], "all of it at once");
}

#[test]
fn a_sign_that_is_not_known_is_refused_with_its_line() {
    let table = [
        (
            "{% for a in b %}",
            "holds {% for a in b %}. Only if, elif, else, endif and include are known here.",
        ),
        (
            "{% if a.b",
            "opens {% and does not close it with %} on the same line",
        ),
        (
            "{{ a.b\n}}",
            "opens {{ and does not close it with }} on the same line",
        ),
        ("{# a #}", "holds a note between {# and #}. Take it out."),
        (
            "{{ name }}",
            "names no field: name. Write it as in contact.first_name.",
        ),
        (
            "{{ a.b | upper }}",
            "holds | upper. Only | default(\"…\") and | leave_out are known here.",
        ),
        (
            "{{ a.b | default(c.d) }}",
            "holds | default(c.d). Only | default(\"…\") and | leave_out are known here.",
        ),
        (
            "{% if a.b == 1 %}x{% endif %}",
            "has a condition that is not known here: a.b == 1. Write a field, not and a field, or a field and is yes.",
        ),
        (
            "{% if a.b %}x",
            "opens a condition that does not end with {% endif %}",
        ),
        (
            "{% if a.b %}x{% else %}y{% else %}z{% endif %}",
            "opens a condition that does not end with {% endif %}",
        ),
        ("x{% endif %}", "has {% endif %} without an if before it"),
        ("{% else %}", "has {% else %} without an if before it"),
        (
            "{% include footer %}",
            "must name the part between quotes, as in {% include \"name\" %}",
        ),
        (
            "{% include \"no\" %}",
            "names a part that does not exist: no",
        ),
        ("a\u{0}", "holds a character that cannot be shown"),
        (
            "{{ a.b }} &#xE000;0&#xE001;",
            "holds a character that cannot be shown",
        ),
        ("a &#057344;", "holds a character that cannot be shown"),
        (
            "a\u{E000}0\u{E001}",
            "holds a character that cannot be shown",
        ),
        (
            "a {% if a.b %}b\n\nc{% endif %}",
            "has a condition around more than one paragraph, so it must begin and end between two paragraphs",
        ),
    ];
    for (body, sentence) in table {
        let found = wrong(&format!("Fine.\n\n{body}"));
        assert_eq!(found, [format!("body.lines.3: {sentence}")], "{body}");
    }
    let sentence = "must begin and end a condition in the same paragraph";
    let expected = [1, 2].map(|line| format!("body.lines.{line}: {sentence}"));
    assert_eq!(wrong("- {% if a.b %}a\n- b{% endif %}"), expected);
}

#[test]
fn a_part_is_taken_in_and_one_that_takes_in_itself_is_stopped() {
    let part = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    let mut parts = Parts::from([
        part("end", "---\n\nBye {{ contact.first_name }}\n"),
        part("wrong", "Fine.\n\n<b>"),
        part("a", "{% include \"b\" %}"),
        part("b", "{% include \"a\" %}"),
    ]);
    let read = read_body("Hi.\n\n{% include \"end\" %}", &parts).expect("blocks");
    assert_eq!(outline(&read), ["Hi.", "---", "Bye {contact.first_name}"]);
    let found = wrong_with("Hi.\n\n{% include \"wrong\" %}", &parts);
    let sentence = "body.lines.3: holds HTML. Take it out, or use a block.";
    assert_eq!(found, [sentence], "at the line that takes it in");
    let found = wrong_with("{% include \"a\" %}", &parts);
    let sentence = "body.lines.1: takes in a part that takes in itself: a";
    assert_eq!(found, [sentence]);
    for half in [
        "{% if a.b %}",
        "{% endif %}",
        "{% else %}",
        "{% endif %}{% if a.b %}",
    ] {
        parts.insert("half".to_owned(), half.to_owned());
        let body = "{% if a.b %}{% include \"half\" %}{% endif %}";
        let sentence =
            "body.lines.1: takes in a part that begins a condition or ends one of another: half";
        assert_eq!(wrong_with(body, &parts), [sentence], "{half}");
    }
    let chain = (1..=6).map(|at| (at.to_string(), format!("{{% include \"{}\" %}}", at + 1)));
    parts.extend(chain);
    parts.insert("7".to_owned(), "Hi.".to_owned());
    assert!(read_body("{% include \"3\" %}", &parts).is_ok());
    let sentence = "body.lines.1: must have at most 5 parts inside each other";
    assert_eq!(wrong_with("{% include \"2\" %}", &parts), [sentence]);
    parts.insert("long".to_owned(), "a".repeat(MARKDOWN_LENGTH / 2 + 1));
    let twice = "{% include \"long\" %}\n\n{% include \"long\" %}";
    let sentence = "body.lines.3: makes the text too long with its parts";
    assert_eq!(wrong_with(twice, &parts), [sentence]);
}

#[test]
fn a_text_has_its_limits() {
    let deep = |depth: usize| {
        let opens = "{% if a.b %}".repeat(depth);
        format!("x{opens}y{}", "{% endif %}".repeat(depth))
    };
    assert!(read_body(&deep(5), &Parts::new()).is_ok());
    let sentence = "body.lines.1: must have at most 5 conditions inside each other";
    assert_eq!(wrong(&deep(6)), [sentence]);
    assert_eq!(wrong(&deep(900)), [sentence]);
    let sentence = "body.lines.1: must have at most 1000 fields and conditions";
    assert_eq!(wrong(&deep(8_000)), [sentence]);
    let quotes = wrong(&format!("{}a", "> ".repeat(90_000)));
    let sentence = "body.lines.1: has too many lists or quotes inside each other";
    assert_eq!(quotes, [sentence]);
    let signs = wrong(&"*a **b ".repeat(20_000));
    let sentence = "body.lines.1: has too many signs in one paragraph";
    assert_eq!(signs, [sentence]);
    let long = wrong(&"a\n\n".repeat(MARKDOWN_LENGTH));
    let sentence = "body.lines.1: makes the text too long: 600000 of 200000 characters.";
    assert_eq!(long, [sentence]);
    let large = "makes the text too large: at most 5000 lines and signs in all.";
    let at_its_line = format!("body.lines.5001: {large}");
    assert_eq!(wrong(&"a\n".repeat(5_001)), [at_its_line]);
    let paragraphs = "a\n".repeat(2_000);
    let stretch = format!("{{% if a.b %}}\n\n{paragraphs}\n{{% endif %}}\n\n");
    let refused = wrong(&stretch.repeat(4));
    assert!(
        matches!(refused.as_slice(), [one] if one.ends_with(large)),
        "{refused:?}"
    );
    let places = "{{ a.b }}\n\n".repeat(1_001);
    let sentence = "body.lines.2001: must have at most 1000 fields and conditions";
    assert_eq!(wrong(&places), [sentence]);
    let tables = format!("{}\n{}\n\n", "|a".repeat(300), "|-".repeat(300)).repeat(160);
    let found = wrong(&tables);
    let last = "body.lines.298: holds a table. Take it out, or use columns.";
    assert_eq!((found.len(), found[99].as_str()), (100, last));
    let many = "a\n\n".repeat(201);
    assert_eq!(wrong(&many), ["body: must be at most 200 blocks"]);
    assert_eq!(wrong(" \n"), ["body: must have at least one block"]);
}

#[test]
fn a_text_the_reader_stops_at_is_refused_and_not_fatal() {
    let mut text = String::new();
    for sign in ["```", "~~~"] {
        write!(text, "- {sign}\n1. a\n\n").expect("a text");
    }
    let refused = read_body(&text, &Parts::new());
    assert!(refused.is_err());
}

#[test]
fn a_subject_is_words_fields_and_conditions_and_no_markdown() {
    let read = |subject: &str| {
        let written = Written::Markdown {
            subject: subject.to_owned(),
            preview: "For {{ contact.company | default(\"you\") }}".to_owned(),
            body: "Hi.".to_owned(),
        };
        read(&written, &Parts::new())
    };
    let subject = "**{{ audience.name }}**{% if contact.first_name %}, {{ contact.first_name | leave_out }}{% endif %} # 1";
    let text = read(subject).expect("a text");
    let expected =
        "**{audience.name}**[contact.first_name: , {contact.first_name|leave out} | ] # 1";
    assert_eq!(words(&text.subject), expected);
    assert_eq!(words(&text.preview), "For {contact.company|you}");
    let refused = |subject| {
        let errors = read(subject).expect_err("refused").errors;
        errors
            .into_iter()
            .map(|error| error.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(refused("Hello\nBcc: tom.berg@example.com"), ["subject"]);
    assert_eq!(refused("{{ name }}"), ["subject"]);
    assert_eq!(refused(" "), ["subject"]);
    let long = "{{ a.b }}".repeat(MARKDOWN_LINE_LENGTH / 9 + 1);
    let errors = read(&long).expect_err("refused").errors;
    let found: Vec<(&str, &str)> = errors
        .iter()
        .map(|error| (error.path.as_str(), error.message.as_str()))
        .collect();
    let sentence = "This text is too long: 2007 of 2000 characters.";
    assert_eq!(found, [("subject", sentence)]);
}

#[test]
fn words_between_quotes_are_never_a_sign() {
    let body = "{{ \"**a** <b> {{ x }} \\\" [b](c)\" }} and {{ contact.name | default('it\\'s }} *you*') }}";
    let expected = "**a** <b> {{ x }} \" [b](c) and {contact.name|it's }} *you*}";
    assert_eq!(blocks(body), [expected]);
}

#[test]
fn a_text_in_blocks_is_checked_and_stays_as_it_is() {
    let text = read_body("Hi {{ contact.first_name }}.", &Parts::new()).expect("a text");
    assert_eq!(
        read(&Written::Blocks(text.clone()), &Parts::new()),
        Ok(text.clone())
    );
    let mut empty = text;
    empty.body.blocks.clear();
    let refused = read(&Written::Blocks(empty), &Parts::new()).expect_err("refused");
    assert_eq!(refused.errors[0].path, "blocks");
}
