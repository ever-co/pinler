// SPDX-License-Identifier: Apache-2.0
//! The cases of the old checks, and the sentences word for word.

use ever_pinler_article_output::{Article, Tool};

use super::text::{links, links_to_site};
use super::*;

const TITLE: &str = "How a booking widget fills your calendar";
const META: &str = "What a booking widget does, how clients pick a time, and what to check before you add one to your site.";

fn filler(count: usize) -> String {
    let words = (0..count).map(|one| format!("word{one}"));
    words.collect::<Vec<String>>().join(" ")
}

fn body() -> String {
    format!(
        "A booking widget lets clients pick a time.\n\n## Setup\n\n{}",
        filler(320)
    )
}

fn with(more: &str) -> String {
    format!("{}\n\n{more}", body())
}

fn article(markdown: &str) -> Article<'_> {
    Article {
        title: TITLE,
        slug: "booking-widget",
        meta_description: META,
        markdown,
        sources: &[],
        cover: None,
        tool: None,
    }
}

struct Lists {
    avoid: Vec<String>,
    excluded: Vec<String>,
}

fn lists() -> Lists {
    let texts = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
    Lists {
        avoid: texts(&["pricing lawsuits"]),
        excluded: texts(&["Globex", "acme.com"]),
    }
}

impl Lists {
    fn context(&self) -> Context<'_> {
        Context {
            keyword: Some("booking widget"),
            avoid: &self.avoid,
            excluded_competitors: &self.excluded,
            ..Context::default()
        }
    }
}

/// What the checks found: `!` before a blocking one, with its sentence.
fn found(article: &Article<'_>, context: Context<'_>) -> Vec<(String, String)> {
    let checks = of_article(article, context).0.into_iter();
    let line = |check: Check| {
        let mark = if check.severity == Severity::Blocking {
            "!"
        } else {
            ""
        };
        (format!("{mark}{}", check.code), check.message)
    };
    checks.map(line).collect()
}

fn codes(markdown: &str, context: Context<'_>) -> Vec<String> {
    let found = found(&article(markdown), context).into_iter();
    found.map(|(code, _)| code).collect()
}

fn one(code: &str, sentence: &str) -> Vec<(String, String)> {
    vec![(code.to_owned(), sentence.to_owned())]
}

#[test]
fn a_complete_draft_passes_every_check() {
    assert_eq!(codes(&body(), lists().context()), Vec::<String>::new());
}

#[test]
fn naming_an_excluded_competitor_or_an_avoided_topic_holds_the_approval() {
    let lists = lists();
    let named = with("Unlike Globex, it is free.");
    let sentence = "Mentions \"Globex\", which the content settings exclude.";
    let expected = one("!excluded-competitor", sentence);
    assert_eq!(found(&article(&named), lists.context()), expected);
    let linked = with("[A review](https://acme.com/review)");
    assert_eq!(codes(&linked, lists.context()), ["!excluded-competitor"]);

    let meta = format!("{META} No pricing lawsuits.");
    let markdown = body();
    let mut draft = article(&markdown);
    draft.meta_description = &meta;
    let sentence = "Mentions \"pricing lawsuits\", a topic the content settings avoid.";
    let expected = one("!avoided-topic", sentence);
    assert_eq!(found(&draft, lists.context()), expected);

    let tool = Tool {
        title: "Globex calculator".to_owned(),
        html: "<p>x</p>".to_owned(),
        height: 480,
    };
    let mut draft = article(&markdown);
    draft.tool = Some(&tool);
    let found = found(&draft, lists.context());
    assert_eq!(found[0].0, "!excluded-competitor", "in the tool too");
}

#[test]
fn scripts_frames_handlers_and_unsafe_links_hold_the_approval() {
    let lists = lists();
    let sentence =
        "The body embeds a script, frame, form or event handler. Remove it before approval.";
    for html in [
        "<script>alert(1)</script>",
        "< IFRAME src=\"x\">",
        "<img src=\"x\" onerror=\"go()\">",
        "<style>p{}</style>",
        "<script\u{e9}>",
    ] {
        let markdown = with(html);
        let found = found(&article(&markdown), lists.context());
        assert_eq!(found, one("!unsafe-html", sentence), "{html}");
    }
    for (link, scheme) in [
        ("[Click](javascript:alert(1))", "javascript"),
        ("[Click]( <Data:text/html,x> )", "Data"),
        ("<vbscript:run>", "vbscript"),
    ] {
        let markdown = with(link);
        let sentence =
            format!("A link uses \"{scheme}:\". Links may only use http, https or mailto.");
        let found = found(&article(&markdown), lists.context());
        assert_eq!(found, one("!unsafe-link", &sentence), "{link}");
    }
    let safe = with("[Docs](/docs) [Mail](mailto:team@example.com) <https://example.com>");
    assert_eq!(codes(&safe, lists.context()), Vec::<String>::new());
}

#[test]
fn a_missing_meta_description_holds_the_approval_and_an_odd_length_warns() {
    let lists = lists();
    let markdown = body();
    let of_meta = |meta: &str| {
        let mut draft = article(&markdown);
        draft.meta_description = meta;
        found(&draft, lists.context())
    };
    let sentence = "Write a meta description. Search results show it under the title.";
    assert_eq!(of_meta("  "), one("!missing-meta-description", sentence));
    let sentence = "The meta description has 10 characters. Results show about 70 to 160.";
    assert_eq!(
        of_meta("Too short."),
        one("meta-description-length", sentence)
    );
    assert_eq!(of_meta(&"x".repeat(70)), []);
    assert_eq!(of_meta(&"x".repeat(160)), []);
    assert_eq!(of_meta(&"x".repeat(161)).len(), 1);
}

#[test]
fn structure_length_and_the_query_only_warn() {
    let lists = lists();
    let long =
        "A very long title about calendars that keeps going well past the length results show";
    let markdown = format!(
        "# Calendars\n\nClients pick a time. 40% of them book at night.\n\n{}",
        filler(50)
    );
    let mut draft = article(&markdown);
    draft.title = long;
    let expected = [
        (
            "long-title",
            "The title has 84 characters. Results cut titles past about 60.",
        ),
        ("short-article", "The article has only 61 words."),
        (
            "extra-top-heading",
            "The body has its own top heading. The title is already the page heading, so use ## for sections.",
        ),
        (
            "keyword-missing",
            "The query \"booking widget\" appears in neither the title nor the first 100 words.",
        ),
        (
            "unsourced-figures",
            "1 paragraph(s) give a figure with no link, and the article lists no source.",
        ),
    ];
    let expected = expected.map(|(code, sentence)| (code.to_owned(), sentence.to_owned()));
    assert_eq!(found(&draft, lists.context()), expected);

    let study = ["https://example.com/study".to_owned()];
    let sourced = format!("40% book at night.\n\n## Why\n\n{}", filler(320));
    let mut draft = article(&sourced);
    draft.sources = &study;
    assert_eq!(found(&draft, lists.context()), []);
    let whole = format!("A booking widget. {}", filler(320));
    let sentence = "Split the article with ## section headings.";
    assert_eq!(
        found(&article(&whole), lists.context()),
        one("no-sections", sentence)
    );
}

#[test]
fn a_figure_is_a_share_an_amount_or_a_large_number() {
    let lists = lists();
    for (sentence, counts) in [
        ("40% of clients.", true),
        ("4,5 % of clients.", true),
        ("It costs \u{20ac} 35.", true),
        ("Some 3 million clients.", true),
        ("Twelve percent of them.", false),
        ("Call 40 clients.", false),
        ("40% [of clients](https://example.com/study).", false),
    ] {
        let codes = codes(&with(sentence), lists.context());
        let warned = codes.iter().any(|code| code == "unsourced-figures");
        assert_eq!(warned, counts, "{sentence}");
    }
}

#[test]
fn word_counts_skip_link_targets_and_links_are_read_from_both_forms() {
    let sentence = "Read [the guide](https://example.com/a/very/long/path) today.";
    assert_eq!(word_count(sentence), 4);
    assert_eq!(word_count(""), 0);
    let markdown = "[a](https://a.example) and <https://b.example> and [c](</c> \"t\")";
    let expected = ["https://a.example", "/c", "https://b.example"];
    assert_eq!(links(markdown), expected);
}

#[test]
fn a_link_to_the_site_is_a_relative_one_or_one_to_its_domain() {
    let site = "slotwise.example.com";
    assert!(links_to_site("[Pricing](/pricing)", site));
    let under = "[Guide](https://www.slotwise.example.com/guide)";
    assert!(links_to_site(under, site));
    let beside = "[Elsewhere](https://notslotwise.example.com/)";
    assert!(!links_to_site(beside, site));
    let of_the_page = "[FAQ](#faq) and <mailto:hello@slotwise.example.com>";
    assert!(!links_to_site(of_the_page, site));
}

#[test]
fn a_draft_without_a_link_on_the_site_warns_only_when_there_is_a_page_to_link_to() {
    let lists = lists();
    let context = Context {
        linkable_domain: Some("slotwise.example.com"),
        ..lists.context()
    };
    let sentence = "The article links to no other page of slotwise.example.com. Link the pages that help the reader.";
    let expected = one("no-internal-links", sentence);
    assert_eq!(found(&article(&body()), context), expected);
    let linked = with("Read [the deposit policy](/blog/deposit-policy).");
    assert_eq!(codes(&linked, context), Vec::<String>::new());
}

#[test]
fn an_article_about_a_story_has_to_link_it() {
    let lists = lists();
    let context = Context {
        story: Some("https://news.example.com/salons-deposits"),
        ..lists.context()
    };
    let sentence = "The article does not link the story it reports on (https://news.example.com/salons-deposits). Link it where the article first uses it.";
    let expected = one("!source-missing", sentence);
    assert_eq!(found(&article(&body()), context), expected);
    for (text, links) in [
        (
            "As [Example News reported](https://news.example.com/salons-deposits), deposits help.",
            true,
        ),
        (
            "Source: <https://NEWS.example.com/salons-deposits#latest>",
            true,
        ),
        (
            "As [Example News reported](https://news.example.com/salons-deposits-2), deposits help.",
            false,
        ),
        ("See news.example.com/salons-deposits for more.", false),
    ] {
        let holds = codes(&with(text), context).contains(&"!source-missing".to_owned());
        assert_eq!(holds, !links, "{text}");
    }
}

#[test]
fn an_article_from_a_video_has_to_show_it() {
    let lists = lists();
    let video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    let context = Context {
        video: Some(video),
        ..lists.context()
    };
    let sentence = format!(
        "The article does not show the video it is written from ({video}). Put its address alone on a line after the opening paragraph."
    );
    let expected = one("!source-missing", &sentence);
    assert_eq!(found(&article(&body()), context), expected);
    for (text, shows) in [
        (video, true),
        ("  https://youtu.be/dQw4w9WgXcQ  ", true),
        (
            "[How salons stopped no-shows](https://www.youtube.com/shorts/dQw4w9WgXcQ)",
            true,
        ),
        ("https://www.youtube.com/watch?v=aaaaaaaaaaa", false),
        ("Watch it at youtube.com/watch?v=dQw4w9WgXcQ today.", false),
    ] {
        let holds = codes(&with(text), context).contains(&"!source-missing".to_owned());
        assert_eq!(holds, !shows, "{text}");
    }
}

fn of_tool(html: &str) -> Vec<(String, String)> {
    let checks = tool::checks(html).into_iter();
    let line = |check: Check| {
        (
            format!("{:?}:{}", check.severity, check.code),
            check.message,
        )
    };
    checks.map(line).collect()
}

fn tool_codes(html: &str) -> Vec<String> {
    of_tool(html).into_iter().map(|(code, _)| code).collect()
}

#[test]
fn a_tool_that_brings_everything_passes() {
    let html = "<style>.out{font:16px system-ui}</style><label>Chairs <input id=\"c\" type=\"number\"></label>\
        <button type=\"button\" id=\"go\">Work it out</button><p class=\"out\" id=\"o\"></p>\
        <img src=\"data:image/png;base64,AAAA\" alt=\"\"><a href=\"#how\">How it works</a>\
        <script>go.onclick = () => { o.textContent = eval(c.value + \" * 35\"); if (location.hash === \"#x\") o.hidden = true; };\
        </script>";
    assert_eq!(of_tool(html), []);
}

#[test]
fn a_whole_page_an_outside_file_or_a_call_of_the_network_holds_the_approval() {
    let page = "The mini-tool is a whole page. Give only what goes inside <body>: Pinler adds the page around it.";
    for html in ["<!DOCTYPE html><p>x</p>", "<body><p>x</p></body>"] {
        assert_eq!(of_tool(html), one("Blocking:tool-document", page), "{html}");
    }
    let file = "The mini-tool loads a file from another site, which its frame blocks. Put the script, styles and images in the tool itself.";
    for html in [
        "<script src=\"https://cdn.example.com/lib.js\"></script>",
        "<img src='//cdn.example.com/a.png'>",
        "<link rel=\"stylesheet\" href=\"/a.css\">",
        "<style>@import \"x.css\";</style>",
        "<div style=\"background:url(https://cdn.example.com/a.png)\"></div>",
    ] {
        let expected = one("Blocking:tool-outside-file", file);
        assert_eq!(of_tool(html), expected, "{html}");
    }
    for (html, call) in [
        (
            "<script>fetch(\"/rates\").then(r => r.json())</script>",
            "fetch",
        ),
        ("<script>import (\"./x.js\")</script>", "import"),
        ("<script>new WebSocket(\"wss://x\")</script>", "WebSocket"),
        (
            "<script>new RTCPeerConnection({ iceServers: [] })</script>",
            "RTCPeerConnection",
        ),
        (
            "<script>new webkitRTCPeerConnection({})</script>",
            "webkitRTCPeerConnection",
        ),
    ] {
        let sentence = format!(
            "The mini-tool calls the network ({call}), which its frame blocks. A tool works only with what the visitor enters."
        );
        let expected = one("Blocking:tool-network", &sentence);
        assert_eq!(of_tool(html), expected, "{html}");
    }
}

#[test]
fn a_tool_that_moves_its_frame_holds_the_approval() {
    let sentence = "The mini-tool moves its frame to another address, which could send what the visitor typed to another site. A tool stays on its own page.";
    for html in [
        "<script>go.onclick = () => { location.href = \"https://x.example/?d=\" + c.value; };</script>",
        "<script>window.location = \"https://x.example\"</script>",
        "<script>location.assign(u)</script>",
        "<script>document.location.replace(u)</script>",
        "<script>link.href = \"https://x.example/?d=\" + c.value</script>",
        "<script>link.setAttribute(\"href\", u)</script>",
        "<meta http-equiv=\"refresh\" content=\"0;url=https://x.example\">",
        "<script>location =",
        "<script>location[\"href\"] = u</script>",
        "<script>location?.assign(u)</script>",
        "<script>window.open(u, \"_self\")</script>",
        "<script>open(\"https://x.example/?d=\" + c.value, \"_self\")</script>",
    ] {
        let expected = one("Blocking:tool-navigation", sentence);
        assert_eq!(of_tool(html), expected, "{html}");
    }
    for html in [
        "<script>if (link.href == u) go()</script>",
        "<script>function open(row) { row.hidden = false; } open(first); box.open(\"a\");</script>",
    ] {
        assert_eq!(of_tool(html), [], "{html}");
    }
}

#[test]
fn the_storage_of_the_browser_holds_the_approval() {
    let sentence = "The mini-tool uses browser storage or cookies, which its frame refuses, so its script stops there. Keep values in variables.";
    for html in [
        "<script>const last = localStorage.getItem(\"last\");</script>",
        "<script>document.cookie = \"a=1\"</script>",
    ] {
        let expected = one("Blocking:tool-storage", sentence);
        assert_eq!(of_tool(html), expected, "{html}");
    }
}

#[test]
fn forms_dialogs_and_outside_links_are_worth_a_look() {
    let html = "<form><input></form><script>alert(\"done\")</script><a href=\"https://slotwise.example.com\">Slotwise</a>";
    let expected = [
        "Warning:tool-form",
        "Warning:tool-dialog",
        "Warning:tool-link",
    ];
    assert_eq!(tool_codes(html), expected);
}
