// SPDX-License-Identifier: Apache-2.0
//! Draws one field of a form: its label, its help, what is wrong with it, and where somebody writes.

use ever_pinler_form_check::{Choice, CountryNames, Fault, Field, Kind, PageTexts, Sent, fill};
use time::Date;

use crate::html::Html;
use crate::style::of_input;

/// With more choices than this a list opens, so that the page stays short.
const MOST_BESIDE_EACH_OTHER: usize = 7;

/// What a field needs to know of its form.
pub(crate) struct Surroundings<'a> {
    pub texts: &'a PageTexts,
    pub countries: &'a CountryNames,
    pub fields: &'a [Field],
    pub sent: Option<&'a Sent>,
    pub news_ticked: bool,
}

/// One field with what is wrong with it.
pub(crate) struct Drawn<'a> {
    pub around: &'a Surroundings<'a>,
    pub field: &'a Field,
    pub fault: Option<Fault>,
}

impl Drawn<'_> {
    pub(crate) fn draw(&self, html: &mut Html) {
        match &self.field.kind {
            Kind::Hidden { .. } => self.hidden(html),
            Kind::YesNo | Kind::News { .. } => self.tick(html),
            Kind::ChooseOne { choices } if self.is_a_list(choices) => {
                self.with_label(html, |one, html| one.list(html, choices));
            }
            Kind::ChooseOne { choices } => self.group(html, choices, "radio", None),
            Kind::ChooseSeveral { choices, at_most } => {
                self.group(html, choices, "checkbox", *at_most);
            }
            Kind::Country => self.with_label(html, Self::countries),
            Kind::LongText => self.with_label(html, Self::long_text),
            _ => self.with_label(html, Self::one_line),
        }
    }

    fn name(&self) -> &str {
        self.field.id.as_str()
    }

    fn typed(&self) -> &str {
        let sent = self.around.sent;
        sent.and_then(|sent| sent.typed(self.name()))
            .unwrap_or_default()
    }

    /// Many choices are a list that opens. Those another field depends on stand open, because every browser knows then
    /// which one is taken.
    fn is_a_list(&self, choices: &[Choice]) -> bool {
        let depends = |one: &Field| {
            let when = one.show_when.as_ref();
            when.is_some_and(|when| when.field == self.field.id)
        };
        choices.len() > MOST_BESIDE_EACH_OTHER && !self.around.fields.iter().any(depends)
    }

    /// The place somebody comes to who follows an error: where they write, or the first of the choices.
    pub(crate) fn first_input(&self) -> String {
        let choices = self.field.kind.choices();
        let first = choices.first().filter(|_| match self.field.kind {
            Kind::ChooseOne { .. } => !self.is_a_list(choices),
            _ => true,
        });
        of_input(&self.field.id, first.map(|one| one.id.as_str()))
    }

    /// A value of the address of the page. One that is always the same stands in no page: the server knows it.
    fn hidden(&self, html: &mut Html) {
        let typed = self.typed();
        if typed.is_empty() {
            return;
        }
        let input = html.tag("input").with("type", "hidden");
        input.with("name", self.name()).with("value", typed).end();
    }

    fn begin(&self, html: &mut Html, tag: &'static str, class: &str) {
        let id = format!("w-{}", self.name());
        let of_a_group = (tag == "fieldset").then(|| self.described()).flatten();
        let tag = html.tag(tag).with("class", class).with("id", &id);
        tag.maybe("aria-describedby", of_a_group.as_deref()).end();
        self.only_if(html);
    }

    /// When the field counts, for a browser that cannot hide it.
    fn only_if(&self, html: &mut Html) {
        let Some(when) = &self.field.show_when else {
            return;
        };
        let texts = self.around.texts;
        let mut fields = self.around.fields.iter();
        let Some(field) = fields.find(|one| one.id == when.field) else {
            return;
        };
        let label = field.label_in(&texts.language);
        let choice = when.choice.as_ref().and_then(|wanted| {
            let mut choices = field.kind.choices().iter();
            choices.find(|one| one.id == *wanted)
        });
        let sentence = match choice {
            Some(choice) => {
                let choice = choice.label_in(&texts.language);
                let values = [("choice", choice), ("field", label)];
                fill(&texts.fields.only_if_chosen, &values)
            }
            None => fill(&texts.fields.only_if_ticked, &[("field", label)]),
        };
        html.raw("<p class=\"only\">");
        html.text(&sentence);
        html.raw("</p>");
    }

    fn with_label(&self, html: &mut Html, input: impl FnOnce(&Self, &mut Html)) {
        self.begin(html, "div", "field");
        html.tag("label")
            .with("for", &of_input(&self.field.id, None))
            .end();
        self.label(html);
        html.raw("</label>");
        self.below_the_label(html, None);
        input(self, html);
        html.raw("</div>");
    }

    fn label(&self, html: &mut Html) {
        let texts = self.around.texts;
        html.text(self.field.label_in(&texts.language));
        if !self.field.needed {
            html.raw(" <span class=\"optional\">(");
            html.text(&texts.fields.optional);
            html.raw(")</span>");
        }
    }

    /// The help and the error. Both are read aloud with the field.
    fn below_the_label(&self, html: &mut Html, at_most: Option<u8>) {
        let texts = self.around.texts;
        if self.has_help() || at_most.is_some() {
            html.tag("p")
                .with("class", "help")
                .with("id", &self.id("h"))
                .end();
            html.text(self.field.help_in(&texts.language).unwrap_or_default());
            if let Some(most) = at_most {
                html.raw(if self.has_help() { " " } else { "" });
                html.text(&texts.count(&texts.fields.at_most, usize::from(most)));
            }
            html.raw("</p>");
        }
        if matches!(self.field.kind, Kind::Day { .. }) {
            html.raw("<p class=\"only\">");
            html.text(&texts.fields.day_help);
            html.raw("</p>");
        }
        if let Some(fault) = &self.fault {
            html.tag("p")
                .with("class", "error")
                .with("id", &self.id("e"))
                .end();
            html.raw("<span class=\"unseen\">");
            html.text(&texts.form.error);
            html.raw(" </span>");
            html.text(&texts.say(fault));
            html.raw("</p>");
        }
    }

    fn has_help(&self) -> bool {
        self.field.help_in(&self.around.texts.language).is_some()
    }

    fn id(&self, letter: &str) -> String {
        format!("{letter}-{}", self.name())
    }

    /// The names of the help and the error of this field.
    fn described(&self) -> Option<String> {
        let most = matches!(
            self.field.kind,
            Kind::ChooseSeveral {
                at_most: Some(_),
                ..
            }
        );
        let help = (self.has_help() || most).then(|| self.id("h"));
        let error = self.fault.is_some().then(|| self.id("e"));
        match (help, error) {
            (Some(help), Some(error)) => Some(format!("{help} {error}")),
            (one, other) => one.or(other),
        }
    }

    /// The attributes every place to write in has.
    fn common<'h>(&self, tag: crate::html::Tag<'h>, class: &str) -> crate::html::Tag<'h> {
        let described = self.described();
        let tag = tag
            .with("class", class)
            .with("id", &of_input(&self.field.id, None));
        let tag = tag.with("name", self.name());
        let tag = tag.maybe("aria-describedby", described.as_deref());
        let tag = tag.maybe("aria-invalid", self.fault.is_some().then_some("true"));
        tag.flag("required", self.field.needed)
    }

    fn one_line(&self, html: &mut Html) {
        let (kind, keyboard, fills) = match &self.field.kind {
            Kind::Name => ("text", None, Some("name")),
            Kind::FirstName => ("text", None, Some("given-name")),
            Kind::LastName => ("text", None, Some("family-name")),
            Kind::Email => ("email", None, Some("email")),
            Kind::Company => ("text", None, Some("organization")),
            Kind::Phone => ("tel", None, Some("tel")),
            Kind::WebAddress => ("url", None, Some("url")),
            Kind::Number { least, .. } => {
                let is_counted = least.is_some_and(|least| !least.is_below_zero());
                ("text", is_counted.then_some("decimal"), Some("off"))
            }
            Kind::Day { .. } => ("date", None, Some("off")),
            _ => ("text", None, None),
        };
        let is_short = matches!(self.field.kind, Kind::Number { .. } | Kind::Day { .. });
        let class = if is_short { "line short" } else { "line" };
        let (from, until) = match self.field.kind {
            Kind::Day { from, until } => (from.map(written), until.map(written)),
            _ => (None, None),
        };
        let typed = self.typed();
        let tag = self.common(html.tag("input").with("type", kind), class);
        let tag = tag
            .maybe("inputmode", keyboard)
            .maybe("autocomplete", fills);
        let tag = tag
            .maybe("min", from.as_deref())
            .maybe("max", until.as_deref());
        // Somebody can write from the other side than the page does.
        let is_words = matches!(kind, "text") && !is_short;
        let tag = tag.maybe("dir", is_words.then_some("auto"));
        let tag = tag.maybe(
            "dir",
            matches!(kind, "email" | "tel" | "url").then_some("ltr"),
        );
        tag.maybe("value", (!typed.is_empty()).then_some(typed))
            .end();
    }

    fn long_text(&self, html: &mut Html) {
        let tag = self.common(html.tag("textarea"), "line");
        tag.with("rows", "6").with("dir", "auto").end();
        // A browser drops the first new line, so there is one that nobody wrote.
        html.raw("\n");
        html.text(self.typed());
        html.raw("</textarea>");
    }

    fn list(&self, html: &mut Html, choices: &[Choice]) {
        let language = &self.around.texts.language;
        let choices = choices.iter();
        let options = choices.map(|one| (one.id.as_str(), one.label_in(language)));
        self.options(html, options, self.typed(), None);
    }

    fn countries(&self, html: &mut Html) {
        let countries = self.around.countries.countries.iter();
        let options = countries.map(|one| (one.code.as_str(), one.name.as_str()));
        let typed = self.typed().to_ascii_uppercase();
        self.options(html, options, &typed, Some("country"));
    }

    fn options<'o>(
        &self,
        html: &mut Html,
        options: impl Iterator<Item = (&'o str, &'o str)>,
        taken: &str,
        fills: Option<&str>,
    ) {
        self.common(html.tag("select"), "line")
            .maybe("autocomplete", fills)
            .end();
        html.raw("<option value=\"\">");
        html.text(&self.around.texts.fields.choose);
        html.raw("</option>");
        for (value, words) in options {
            let tag = html.tag("option").with("value", value);
            tag.flag("selected", value == taken).end();
            html.text(words);
            html.raw("</option>");
        }
        html.raw("</select>");
    }

    /// Choices that stand open, with the question above all of them.
    fn group(&self, html: &mut Html, choices: &[Choice], kind: &'static str, at_most: Option<u8>) {
        self.begin(html, "fieldset", "field");
        html.raw("<legend>");
        self.label(html);
        html.raw("</legend>");
        self.below_the_label(html, at_most);
        for choice in choices {
            let id = of_input(&self.field.id, Some(choice.id.as_str()));
            let sent = self.around.sent;
            let is_taken = sent.is_some_and(|sent| sent.has(self.name(), choice.id.as_str()));
            html.raw("<div class=\"choice\">");
            let tag = html.tag("input").with("type", kind).with("id", &id);
            let tag = tag
                .with("name", self.name())
                .with("value", choice.id.as_str());
            let tag = tag.maybe("aria-invalid", self.fault.is_some().then_some("true"));
            // Of ticks each would be needed, which nobody means.
            let is_needed = self.field.needed && kind == "radio";
            tag.flag("required", is_needed)
                .flag("checked", is_taken)
                .end();
            html.tag("label").with("for", &id).end();
            html.text(choice.label_in(&self.around.texts.language));
            html.raw("</label></div>");
        }
        html.raw("</fieldset>");
    }

    fn tick(&self, html: &mut Html) {
        let is_news = matches!(self.field.kind, Kind::News { .. });
        let is_set = match self.around.sent {
            Some(sent) => sent.is_ticked(self.name()),
            None => is_news && self.around.news_ticked,
        };
        self.begin(html, "div", "field");
        html.raw("<div class=\"choice\">");
        let tag = html
            .tag("input")
            .with("type", "checkbox")
            .with("value", "yes");
        self.common(tag, "tick").flag("checked", is_set).end();
        html.tag("label")
            .with("for", &of_input(&self.field.id, None))
            .end();
        // The words beside news are those a person agreed to. Nothing is added to them.
        if is_news {
            html.text(self.field.label_in(&self.around.texts.language));
        } else {
            self.label(html);
        }
        html.raw("</label></div>");
        self.below_the_label(html, None);
        html.raw("</div>");
    }
}

/// A day as a browser takes it.
fn written(day: Date) -> String {
    day.to_string()
}
