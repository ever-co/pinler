// SPDX-License-Identifier: Apache-2.0
//! The week that ended: the four figures of the overview with their answers, the clear moves by engine, the prompts that
//! began to lead to competitors only, and companies named for the first time. Told once, on the first day after its
//! Sunday is counted. Whoever has a rule for it reads it in the inbox or by mail.

use std::collections::BTreeSet;

use ever_pinler_answer_text::keys::name_key;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::ModuleContext;
use time::{Date, Duration};
use uuid::Uuid;

use crate::domain::watch::news;
use crate::events::{NewCompanies, WeekFigure, WeekMove, WeekSummed};
use crate::http::{FigureOverTime, Week, found_companies, week_of};
use crate::store::figures::{Days, Filter};
use crate::store::names_seen::{first_days, noted_since};
use crate::store::notices::{forget, remember, told, told_within};
use crate::tables::kinds::NoticeKind;

/// The clear moves it names.
const MOVES: usize = 3;
/// The days before the week from which the names must be noted, or every company would be new.
const NOTED_FOR: i64 = 28;

/// The last week from Monday to Sunday that ended on this day or before it.
pub(crate) fn week_ended(last: Date) -> Days {
    let past = i64::from(last.weekday().number_days_from_sunday());
    let to = last.saturating_sub(Duration::days(past));
    Days {
        from: to.saturating_sub(Duration::days(6)),
        to,
    }
}

/// Tells of the last whole week, unless it was told or no answer came in it.
pub(crate) async fn tell_of_the_week(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    last: Date,
) -> Result<(), JobError> {
    let days = week_ended(last);
    let kind = NoticeKind::Week;
    let day = u128::from(days.to.to_julian_day().unsigned_abs());
    let this = BTreeSet::from([Uuid::from_u128(day)]);
    let found = news(&told(txn, project, kind).await?, &this);
    if found.began.is_empty() {
        return Ok(());
    }
    let Some(week) = week_of(txn, project, days).await? else {
        return Ok(());
    };
    if week.answers == 0 {
        return Ok(());
    }
    forget(txn, project, kind, &found.ended).await?;
    remember(txn, cx.ids(), project, kind, &found.began, cx.now()).await?;
    // A gap is told the day after the answers that opened it.
    let looks = days.from.midnight().assume_utc() + Duration::DAY;
    let looks = looks..looks + Duration::WEEK;
    let gaps = told_within(txn, project, NoticeKind::Gap, looks).await?;
    let summed = WeekSummed {
        new_gaps: usize::try_from(gaps).unwrap_or(usize::MAX),
        new_companies: named_first(txn, project, days).await?,
        ..figures_of(&week, project, days)
    };
    cx.events().emit(txn, &summed).await?;
    Ok(())
}

/// How many companies that nobody tracks are named in these days and were in no answer before, and since when Pinler
/// knows. Nothing while the names are noted for less than four weeks before these days.
pub(crate) async fn named_first(
    txn: &TenantTxn,
    project: Uuid,
    days: Days,
) -> Result<Option<NewCompanies>, JobError> {
    let since = noted_since(txn, project).await?;
    let old_enough = days.from.saturating_sub(Duration::days(NOTED_FOR));
    let Some(since) = since.filter(|since| *since <= old_enough) else {
        return Ok(None);
    };
    let (_, named) = found_companies(txn, project, &Filter::default(), days).await?;
    let keys = named.iter().map(|one| name_key(&one.name)).collect();
    let first = first_days(txn, project, keys).await?;
    let new = first.values().filter(|day| **day >= days.from);
    Ok(Some(NewCompanies {
        count: new.count(),
        since: since.to_string(),
    }))
}

fn figures_of(week: &Week, project: Uuid, days: Days) -> WeekSummed {
    let of = |figure: &Option<FigureOverTime>| {
        figure.as_ref().map(|figure| WeekFigure {
            value: figure.value,
            before: figure.before,
            answers: figure.answers,
            few: figure.few,
            changed: figure.changed,
        })
    };
    let by_engine = week.engines.iter().zip(&week.brand.by_engine);
    let mut moves: Vec<WeekMove> = by_engine
        .filter_map(|(engine, figure)| {
            let figure = figure.as_ref().filter(|figure| figure.changed)?;
            Some(WeekMove {
                engine: engine.id,
                route: engine.route.clone(),
                value: figure.value,
                before: figure.before?,
            })
        })
        .collect();
    let size = |one: &WeekMove| (one.value - one.before).abs();
    moves.sort_by(|one, other| size(other).total_cmp(&size(one)));
    moves.truncate(MOVES);
    WeekSummed {
        project,
        from: days.from.to_string(),
        to: days.to.to_string(),
        answers: week.answers,
        visibility: of(&week.brand.visibility),
        share_of_voice: of(&week.brand.share_of_voice),
        position: of(&week.brand.position),
        tone: of(&week.brand.tone),
        moves,
        new_gaps: 0,
        new_companies: None,
    }
}

fn percent(share: f64) -> String {
    format!("{:.0}%", (share * 100.0).round())
}

fn tenths(value: f64) -> String {
    format!("{value:.1}")
}

fn of_hundred(value: f64) -> String {
    format!("{:.0} of 100", value.round())
}

/// A count with commas between its thousands.
fn count(count: i64) -> String {
    let digits = count.to_string();
    let mut written = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// What the week says, a line each.
pub(crate) fn lines(week: &WeekSummed) -> Vec<String> {
    let mut lines = vec![format!(
        "{} to {}: {} answers.",
        week.from,
        week.to,
        count(week.answers)
    )];
    let figures = [
        ("Visibility", &week.visibility, percent as fn(f64) -> String),
        ("Share of voice", &week.share_of_voice, percent),
        ("Position", &week.position, tenths),
        ("Tone", &week.tone, of_hundred),
    ];
    for (name, figure, write) in figures {
        let Some(figure) = figure else { continue };
        let before = figure.before.map(|before| {
            let how = match (figure.few, figure.changed) {
                (true, _) => "too few answers to compare",
                (false, true) => "a clear change",
                (false, false) => "no clear change",
            };
            format!(", {} the week before ({how})", write(before))
        });
        lines.push(format!(
            "{name}: {} in {} answers{}.",
            write(figure.value),
            count(figure.answers),
            before.unwrap_or_default()
        ));
    }
    for one in &week.moves {
        lines.push(format!(
            "Visibility on {}: {}, {} the week before.",
            one.route,
            percent(one.value),
            percent(one.before)
        ));
    }
    match week.new_gaps {
        0 => {}
        1 => lines.push("1 prompt began to lead to competitors only.".to_owned()),
        many => lines.push(format!("{many} prompts began to lead to competitors only.")),
    }
    lines.extend(new_companies(week.new_companies.as_ref()));
    lines
}

/// The line about companies named for the first time, if there are any.
pub(crate) fn new_companies(found: Option<&NewCompanies>) -> Option<String> {
    let NewCompanies { count, since } = found?;
    let companies = match count {
        0 => return None,
        1 => "1 company".to_owned(),
        many => format!("{many} companies"),
    };
    Some(format!(
        "Answers name {companies} you do not track for the first time since {since}, when Pinler began to note names."
    ))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_week_ends_on_its_sunday_and_waits_for_it() {
        let week = |last| {
            let days = week_ended(last);
            (days.from, days.to)
        };
        let ended = (date!(2026 - 12 - 14), date!(2026 - 12 - 20));
        assert_eq!(week(date!(2026 - 12 - 20)), ended, "the Sunday itself");
        assert_eq!(week(date!(2026 - 12 - 26)), ended, "the Saturday after");
        assert_eq!(week(date!(2026 - 12 - 27)).0, date!(2026 - 12 - 21));
    }

    #[test]
    fn the_week_reads_as_the_overview_shows_it() {
        let new = |count| NewCompanies {
            count,
            since: "2026-11-03".to_owned(),
        };
        let figure = |value, before, changed| {
            Some(WeekFigure {
                value,
                before,
                answers: 1_204,
                few: false,
                changed,
            })
        };
        let week = WeekSummed {
            project: Uuid::nil(),
            from: "2026-12-14".to_owned(),
            to: "2026-12-20".to_owned(),
            answers: 1_250_000,
            visibility: figure(0.421, Some(0.39), true),
            share_of_voice: figure(0.3, Some(0.3), false),
            position: figure(1.84, None, false),
            tone: Some(WeekFigure {
                value: 71.4,
                before: Some(60.0),
                answers: 12,
                few: true,
                changed: false,
            }),
            moves: vec![WeekMove {
                engine: Uuid::nil(),
                route: "test-model".to_owned(),
                value: 0.41,
                before: 0.53,
            }],
            new_gaps: 1,
            new_companies: Some(new(2)),
        };
        let expected = [
            "2026-12-14 to 2026-12-20: 1,250,000 answers.",
            "Visibility: 42% in 1,204 answers, 39% the week before (a clear change).",
            "Share of voice: 30% in 1,204 answers, 30% the week before (no clear change).",
            "Position: 1.8 in 1,204 answers.",
            "Tone: 71 of 100 in 12 answers, 60 of 100 the week before (too few answers to compare).",
            "Visibility on test-model: 41%, 53% the week before.",
            "1 prompt began to lead to competitors only.",
            "Answers name 2 companies you do not track for the first time since 2026-11-03, when Pinler began to note names.",
        ];
        assert_eq!(lines(&week), expected);
        assert_eq!(new_companies(Some(&new(0))), None);
        assert_eq!(new_companies(None), None, "nobody knows yet");
    }
}
