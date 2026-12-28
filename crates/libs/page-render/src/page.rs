// SPDX-License-Identifier: Apache-2.0
//! The page around the parts: its head, the name and the logo, the other languages, and the lines at its end.

use std::collections::BTreeMap;

use ever_pinler_form_check::{PageTexts, fill};
use ever_pinler_templates_api::{Blocks, BrandValues, PictureId};

use crate::blocks::{Drawing, begin_link, has_title};
use crate::form::Filling;
use crate::html::Html;
use crate::link::is_page_link;
use crate::look::{FormPlace, Look, Scheme};
use crate::part::{Part, QUESTIONS_PLACE, Question, in_language};
use crate::style;

/// The pictures a page can show. One that is not there is left out of the page.
pub type Pictures = BTreeMap<PictureId, Picture>;

/// A picture, as it is given out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its address: a path of this server, or `https`.
    pub address: String,
    /// How wide it is, in pixels.
    pub width: u32,
    /// How high it is, in pixels.
    pub height: u32,
}

/// The same page in another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherLanguage {
    /// The tag of the language, such as `de`.
    pub language: String,
    /// Its name in the language itself.
    pub name: String,
    /// The path of the page in it.
    pub address: String,
}

/// What search engines are told. A page without it asks them to stay away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Search<'a> {
    /// What the page is about, in a sentence.
    pub description: &'a str,
    /// The one address of the page.
    pub canonical: &'a str,
}

/// A page, ready to be drawn. The same values give the same bytes.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    /// The sentences of its language, and the side a line begins on.
    pub texts: &'a PageTexts,
    /// Its title.
    pub title: &'a str,
    /// What the form chose for its page.
    pub look: &'a Look,
    /// The brand of the project, as it was when the version was frozen.
    pub brand: &'a BrandValues,
    /// The pictures.
    pub pictures: &'a Pictures,
    /// Every language of the page, this one too. With one there is no line for them.
    pub languages: &'a [OtherLanguage],
    /// The path of "Report this page".
    pub report: Option<&'a str>,
    /// What search engines are told.
    pub search: Option<Search<'a>>,
    /// The word that lets the look of this answer count, and of no other.
    pub nonce: &'a str,
    /// A script of Pinler that makes errors appear sooner. Nothing depends on it.
    pub script: Option<&'a str>,
    /// What the page shows.
    pub shows: Shows<'a>,
}

/// What a page shows.
#[derive(Debug, Clone, Copy)]
pub enum Shows<'a> {
    /// The form with everything around it.
    Form {
        /// The parts of the page.
        parts: &'a [Part],
        /// The form.
        form: Filling<'a>,
    },
    /// What somebody reads after they sent the form.
    Thanks(Thanks<'a>),
    /// A sentence, when there is no form.
    Says(Says<'a>),
}

/// The page after sending. It is the same for everybody: it never says what is known about a person.
#[derive(Debug, Clone, Copy, Default)]
pub struct Thanks<'a> {
    /// The heading of the form. Left out: "Thank you!" in the language of the page.
    pub heading: Option<&'a str>,
    /// The line below it.
    pub text: Option<&'a str>,
    /// Whether the line about news belongs there, because the form offers some.
    pub news: bool,
    /// Where it goes on: the words on the button, and an address with `https`.
    pub go_on: Option<(&'a str, &'a str)>,
    /// What was sent, to print or to keep.
    pub kept: &'a [Kept],
}

/// A page with a sentence and no form.
#[derive(Debug, Clone, Copy, Default)]
pub struct Says<'a> {
    /// The sentence.
    pub heading: &'a str,
    /// What to do now.
    pub text: Option<&'a str>,
    /// What somebody had written, so that they can copy it.
    pub kept: &'a [Kept],
}

/// What somebody wrote in one field, in words for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// What the field asks.
    pub label: String,
    /// What they answered.
    pub value: String,
}

impl Picture {
    /// The picture. Its size stands in the page, so nothing jumps when it comes.
    pub(crate) fn draw(&self, html: &mut Html, words: &str, is_first: bool) {
        let size = |pixels: u32| pixels.to_string();
        let tag = html
            .tag("img")
            .with("src", &self.address)
            .with("alt", words);
        let tag = tag
            .with("width", &size(self.width))
            .with("height", &size(self.height));
        let tag = tag.maybe("fetchpriority", is_first.then_some("high"));
        tag.maybe("loading", (!is_first).then_some("lazy")).end();
    }
}

impl Page<'_> {
    /// Writes the page.
    #[must_use]
    pub fn draw(&self) -> String {
        let mut html = Html::default();
        let direction = self.texts.direction.as_str();
        html.raw("<!doctype html>\n");
        let tag = html.tag("html").with("lang", self.texts.language.as_str());
        tag.with("dir", direction).end();
        self.head(&mut html);
        html.raw("<body>");
        let is_beside = self.look.form == FormPlace::Beside && self.has_parts();
        html.raw(if is_beside {
            "<div class=\"page beside\">"
        } else {
            "<div class=\"page\">"
        });
        self.top(&mut html);
        html.raw("<main>");
        self.first_picture(&mut html);
        let mut drawing = Drawing::new(self.pictures);
        match &self.shows {
            Shows::Form { parts, form } => self.parts(&mut html, &mut drawing, parts, form),
            Shows::Thanks(thanks) => self.thanks(&mut html, &mut drawing, thanks),
            Shows::Says(says) => {
                drawing.title(&mut html, says.heading);
                paragraph(&mut html, says.text);
                kept(&mut html, says.kept);
            }
        }
        html.raw("</main>");
        self.foot(&mut html);
        html.raw("</div>");
        if let Some(script) = self.script {
            html.tag("script")
                .with("nonce", self.nonce)
                .with("src", script)
                .flag("defer", true)
                .end();
            html.raw("</script>");
        }
        html.raw("</body></html>\n");
        html.finish()
    }

    /// Whether there is something the form can stand beside.
    fn has_parts(&self) -> bool {
        let Shows::Form { parts, .. } = &self.shows else {
            return false;
        };
        !matches!(parts.first(), Some(Part::Form) | None)
    }

    fn head(&self, html: &mut Html) {
        html.raw("<head><meta charset=\"utf-8\">");
        html.raw("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>");
        let has_errors = matches!(&self.shows, Shows::Form { form, .. } if !form.wrong.is_empty());
        if has_errors {
            let sentence = &self.texts.form.title_with_errors;
            html.text(&fill(sentence, &[("title", self.title)]));
        } else {
            html.text(self.title);
        }
        html.raw("</title>");
        match &self.search {
            Some(search) => {
                let about = html.tag("meta").with("name", "description");
                about.with("content", search.description).end();
                let address = html.tag("link").with("rel", "canonical");
                address.with("href", search.canonical).end();
            }
            None => html.raw("<meta name=\"robots\" content=\"noindex\">"),
        }
        html.tag("style").with("nonce", self.nonce).end();
        html.rules(&self.rules());
        html.raw("</style></head>");
    }

    fn rules(&self) -> String {
        let mut css = style::base(self.brand, self.look.scheme);
        if let Shows::Form { parts, form } = &self.shows {
            css.push_str(&style::spaces(self.texts_of(parts).into_iter()));
            css.push_str(&style::show_when(form.fields));
        }
        css
    }

    /// The texts of these parts in the language of the page.
    fn texts_of<'p>(&self, parts: &'p [Part]) -> Vec<&'p Blocks> {
        let language = &self.texts.language;
        let mut texts = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => texts.extend(in_language(text, language)),
                Part::Questions(questions) => {
                    let answers = questions.iter();
                    texts.extend(answers.filter_map(|one| in_language(&one.answer, language)));
                }
                Part::Form => {}
            }
        }
        texts
    }

    fn top(&self, html: &mut Html) {
        html.raw("<header class=\"top\">");
        if !self.logo(html) {
            html.raw("<span class=\"name\">");
            html.text(&self.brand.name);
            html.raw("</span>");
        }
        self.other_languages(html);
        html.raw("</header>");
    }

    /// The logo with the name as its words. In the dark the one for the dark, else the usual one on a light plate.
    fn logo(&self, html: &mut Html) -> bool {
        let find = |id: Option<PictureId>| id.and_then(|id| self.pictures.get(&id));
        let Some(light) = find(self.brand.logo) else {
            return false;
        };
        let name = &self.brand.name;
        let dark = find(self.brand.logo_dark);
        match (self.look.scheme, dark) {
            (Scheme::Light, _) => {
                html.raw("<span class=\"logo\">");
                light.draw(html, name, true);
            }
            (Scheme::Dark, Some(dark)) => {
                html.raw("<span class=\"logo\">");
                dark.draw(html, name, true);
            }
            (Scheme::Device, Some(dark)) => {
                html.raw("<span class=\"logo\"><picture>");
                let source = html
                    .tag("source")
                    .with("media", "(prefers-color-scheme:dark)");
                source.with("srcset", &dark.address).end();
                light.draw(html, name, true);
                html.raw("</picture>");
            }
            (Scheme::Dark | Scheme::Device, None) => {
                html.raw("<span class=\"logo plate\">");
                light.draw(html, name, true);
            }
        }
        html.raw("</span>");
        true
    }

    fn other_languages(&self, html: &mut Html) {
        if self.languages.len() < 2 {
            return;
        }
        let nav = html.tag("nav").with("class", "languages");
        nav.with("aria-label", &self.texts.form.languages).end();
        html.raw("<ul>");
        for one in self.languages {
            html.raw("<li>");
            let is_this = one.language == self.texts.language.as_str();
            let tag = html
                .tag("a")
                .with("href", &one.address)
                .with("lang", &one.language);
            let tag = tag.with("hreflang", &one.language);
            tag.maybe("aria-current", is_this.then_some("true")).end();
            html.text(&one.name);
            html.raw("</a></li>");
        }
        html.raw("</ul></nav>");
    }

    fn first_picture(&self, html: &mut Html) {
        let Some(top) = &self.look.picture else {
            return;
        };
        let is_a_form = matches!(self.shows, Shows::Form { .. });
        let Some(picture) = self.pictures.get(&top.picture).filter(|_| is_a_form) else {
            return;
        };
        let words = in_language(&top.words, &self.texts.language);
        html.raw("<div class=\"first\">");
        picture.draw(html, words.map_or("", String::as_str), true);
        html.raw("</div>");
    }

    fn parts(
        &self,
        html: &mut Html,
        drawing: &mut Drawing<'_>,
        parts: &[Part],
        form: &Filling<'_>,
    ) {
        if !self.texts_of(parts).into_iter().any(has_title) {
            drawing.title(html, self.title);
        }
        let place = parts.iter().position(|part| *part == Part::Form);
        let (before, after) = parts.split_at(place.unwrap_or(parts.len()));
        let is_beside = self.look.form == FormPlace::Beside && !before.is_empty();
        html.raw(if is_beside {
            "<div class=\"both\"><div>"
        } else {
            ""
        });
        self.some_parts(html, drawing, before);
        html.raw(if is_beside { "</div>" } else { "" });
        form.draw(html, self.texts);
        html.raw(if is_beside {
            "</div><div class=\"after\">"
        } else {
            ""
        });
        self.some_parts(html, drawing, after);
        html.raw(if is_beside { "</div>" } else { "" });
    }

    fn some_parts(&self, html: &mut Html, drawing: &mut Drawing<'_>, parts: &[Part]) {
        for part in parts {
            match part {
                Part::Text(text) => {
                    if let Some(text) = in_language(text, &self.texts.language) {
                        drawing.blocks(html, &text.blocks);
                    }
                }
                Part::Questions(questions) => self.questions(html, drawing, questions),
                // It is drawn once, wherever it stands again.
                Part::Form => {}
            }
        }
    }

    fn questions(&self, html: &mut Html, drawing: &mut Drawing<'_>, questions: &[Question]) {
        let language = &self.texts.language;
        html.tag("section").with("id", QUESTIONS_PLACE).end();
        drawing.heading(html, &self.texts.form.questions);
        for one in questions {
            html.raw("<details><summary>");
            html.text(in_language(&one.question, language).map_or("", String::as_str));
            html.raw("</summary><div>");
            if let Some(answer) = in_language(&one.answer, language) {
                drawing.blocks(html, &answer.blocks);
            }
            html.raw("</div></details>");
        }
        html.raw("</section>");
    }

    fn thanks(&self, html: &mut Html, drawing: &mut Drawing<'_>, thanks: &Thanks<'_>) {
        let own = &self.texts.thanks;
        drawing.title(html, thanks.heading.unwrap_or(&own.heading));
        paragraph(html, Some(thanks.text.unwrap_or(&own.text)));
        paragraph(html, thanks.news.then_some(own.news.as_str()));
        if let Some((words, address)) = thanks.go_on.filter(|(_, address)| is_page_link(address)) {
            html.raw("<p>");
            begin_link(html, address, Some("button"));
            html.text(words);
            html.raw("</a></p>");
        }
        if !thanks.kept.is_empty() {
            drawing.heading(html, &own.what_you_sent);
            kept(html, thanks.kept);
        }
    }

    /// Who stands behind the page, and the way to report it.
    fn foot(&self, html: &mut Html) {
        let brand = self.brand;
        html.raw("<footer class=\"foot\">");
        let name = brand.legal_name.as_deref().unwrap_or(&brand.name);
        let lines = [
            Some(name),
            brand.postal_address.as_deref(),
            brand.legal_line.as_deref(),
            brand.footer_line.as_deref(),
        ];
        for line in lines {
            paragraph(html, line);
        }
        let addresses = brand.footer_links.iter();
        let addresses: Vec<_> = addresses.filter(|one| is_page_link(&one.address)).collect();
        if !addresses.is_empty() {
            html.raw("<ul>");
            for link in addresses {
                html.raw("<li>");
                begin_link(html, &link.address, None);
                html.text(&link.word);
                html.raw("</a></li>");
            }
            html.raw("</ul>");
        }
        if let Some(report) = self.report {
            html.raw("<p class=\"report\">");
            html.tag("a")
                .with("href", report)
                .with("rel", "nofollow")
                .end();
            html.text(&self.texts.report.link);
            html.raw("</a></p>");
        }
        html.raw("</footer>");
    }
}

/// A paragraph, when there are words for one.
fn paragraph(html: &mut Html, words: Option<&str>) {
    let Some(words) = words.filter(|words| !words.trim().is_empty()) else {
        return;
    };
    html.raw("<p>");
    html.text(words);
    html.raw("</p>");
}

fn kept(html: &mut Html, kept: &[Kept]) {
    if kept.is_empty() {
        return;
    }
    html.raw("<dl class=\"kept\">");
    for one in kept {
        html.raw("<dt>");
        html.text(&one.label);
        html.raw("</dt><dd dir=\"auto\">");
        html.text(&one.value);
        html.raw("</dd>");
    }
    html.raw("</dl>");
}
