// SPDX-License-Identifier: Apache-2.0
//! What is wrong with one value.

use time::Date;

use crate::amount::Amount;

/// What is wrong with a value. The sentence comes from [`PageTexts::say`](crate::PageTexts::say), so a person and a program
/// read the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// It is needed and empty.
    Needed,
    /// A choice is needed and none was taken.
    NeededChoice,
    /// The tick is needed and not set.
    NeededTick,
    /// It is no e-mail address.
    Email,
    /// An e-mail address with letters before the @ that mail servers do not take everywhere.
    EmailLetters,
    /// It is no web address.
    WebAddress,
    /// It is no number of a telephone.
    Phone,
    /// It is no country of the list.
    Country,
    /// It is no number, or has more digits than are kept.
    Number,
    /// The number is below the lowest one.
    NumberLow(Amount),
    /// The number is above the highest one.
    NumberHigh(Amount),
    /// It is no day.
    Day,
    /// The day is before the first one.
    DayEarly(Date),
    /// The day is after the last one.
    DayLate(Date),
    /// The text is too long.
    TooLong {
        /// How many characters fit.
        most: usize,
        /// How many it has.
        now: usize,
    },
    /// It is none of the choices.
    Choice,
    /// More choices were taken than are allowed.
    TooMany(u8),
    /// A value nobody types was changed on the way.
    Changed,
    /// All values together are too large. It stands at the largest one.
    TooLarge,
    /// A program sent something that is neither a text nor a number nor a list.
    Odd,
}

impl Fault {
    /// The name of the fault for programs. It never changes.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Needed => "needed",
            Self::NeededChoice => "needed_choice",
            Self::NeededTick => "needed_tick",
            Self::Email => "email",
            Self::EmailLetters => "email_letters",
            Self::WebAddress => "web_address",
            Self::Phone => "phone",
            Self::Country => "country",
            Self::Number => "number",
            Self::NumberLow(_) => "number_low",
            Self::NumberHigh(_) => "number_high",
            Self::Day => "day",
            Self::DayEarly(_) => "day_early",
            Self::DayLate(_) => "day_late",
            Self::TooLong { .. } => "too_long",
            Self::Choice => "choice",
            Self::TooMany(_) => "too_many",
            Self::Changed => "changed",
            Self::TooLarge => "too_large",
            Self::Odd => "odd",
        }
    }
}
