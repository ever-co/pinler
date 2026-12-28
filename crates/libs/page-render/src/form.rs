// SPDX-License-Identifier: Apache-2.0
//! Draws the form with what somebody typed and what is wrong with it.

use ever_pinler_form_check::{CountryNames, Field, PageTexts, Sent, Wrong, fill};

use crate::field::{Drawn, Surroundings};
use crate::html::Html;
use crate::part::FORM_PLACE;

/// The name of the signed number of a page. A name of a field has no line below, so none can be this one.
pub const PAGE_TOKEN: &str = "_page";

/// The name of the field that only programs fill in. People never see it.
pub const TRAP: &str = "your_website";

/// The form of a page, and everything that belongs to filling it in.
#[derive(Debug, Clone, Copy)]
pub struct Filling<'a> {
    /// The fields.
    pub fields: &'a [Field],
    /// The names of the countries in the language of the page.
    pub countries: &'a CountryNames,
    /// The path the answer is sent to.
    pub action: &'a str,
    /// The signed number of this page.
    pub token: &'a str,
    /// The words on the button. Left out: "Send" in the language of the page.
    pub button: Option<&'a str>,
    /// What was typed, on a page that comes back, or what stood in the address for a value nobody sees.
    pub sent: Option<&'a Sent>,
    /// What is wrong, in the order of the form.
    pub wrong: &'a [Wrong],
    /// A sentence above the form, such as "Press the button once more."
    pub notice: Option<&'a str>,
    /// Whether the tick beside news is there at the start. It may be only for a country whose rules somebody signed that say
    /// so, and never when the country is not known.
    pub news_ticked: bool,
    /// Who gets the answer.
    pub company: &'a str,
    /// The privacy page.
    pub privacy: Option<&'a str>,
}

impl Filling<'_> {
    pub(crate) fn draw(&self, html: &mut Html, texts: &PageTexts) {
        html.tag("section")
            .with("class", "ask")
            .with("id", FORM_PLACE)
            .end();
        let form = html
            .tag("form")
            .with("method", "post")
            .with("action", self.action);
        form.with("accept-charset", "utf-8")
            .flag("novalidate", true)
            .end();
        let around = Surroundings {
            texts,
            countries: self.countries,
            fields: self.fields,
            sent: self.sent,
            news_ticked: self.news_ticked,
        };
        self.what_to_change(html, &around);
        if let Some(notice) = self.notice {
            html.raw("<p class=\"notice\" role=\"alert\">");
            html.text(notice);
            html.raw("</p>");
        }
        for field in self.fields {
            let wrong = self.wrong.iter().find(|one| one.field == field.id);
            let drawn = Drawn {
                around: &around,
                field,
                fault: wrong.map(|one| one.fault),
            };
            drawn.draw(html);
        }
        self.end(html, texts);
        html.raw("</form></section>");
    }

    /// The list of what has to be changed. Each line leads to its field, and the page opens with it.
    fn what_to_change(&self, html: &mut Html, around: &Surroundings<'_>) {
        if self.wrong.is_empty() {
            return;
        }
        let texts = around.texts;
        html.raw("<div class=\"change\" role=\"alert\" tabindex=\"-1\" autofocus><h2>");
        html.text(&texts.count(&texts.form.to_change, self.wrong.len()));
        html.raw("</h2><ul>");
        for one in self.wrong {
            let field = self.fields.iter().find(|field| field.id == one.field);
            let Some(field) = field else { continue };
            let drawn = Drawn {
                around,
                field,
                fault: Some(one.fault),
            };
            html.raw("<li>");
            let place = format!("#{}", drawn.first_input());
            html.tag("a").with("href", &place).end();
            html.text(field.label_in(&texts.language));
            html.raw("</a>: ");
            html.text(&texts.say(&one.fault));
            html.raw("</li>");
        }
        html.raw("</ul></div>");
    }

    fn end(&self, html: &mut Html, texts: &PageTexts) {
        html.raw("<div class=\"trap\" aria-hidden=\"true\">");
        html.tag("label").with("for", TRAP).end();
        html.text(&texts.form.leave_empty);
        html.raw("</label>");
        let trap = html.tag("input").with("id", TRAP).with("name", TRAP);
        trap.with("tabindex", "-1")
            .with("autocomplete", "off")
            .end();
        html.raw("</div>");
        let token = html
            .tag("input")
            .with("type", "hidden")
            .with("name", PAGE_TOKEN);
        token.with("value", self.token).end();
        html.raw("<div><button type=\"submit\">");
        html.text(self.button.unwrap_or(&texts.form.send));
        html.raw("</button><p class=\"who\">");
        let company = [("company", self.company)];
        html.text(&fill(&texts.form.who_gets_it, &company));
        if let Some(privacy) = self.privacy.filter(|one| crate::link::is_page_link(one)) {
            html.raw(" ");
            crate::blocks::begin_link(html, privacy, None);
            html.text(&texts.form.privacy);
            html.raw("</a>");
        }
        html.raw("</p></div>");
    }
}
