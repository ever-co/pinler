// SPDX-License-Identifier: Apache-2.0
//! What a server answers: a number of three digits, and words that repeat for each line.

/// The most lines of one answer. A greeting with every ability has about twenty.
const MOST_LINES: usize = 100;

/// The answer without its words, which can repeat an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The three digits.
    pub code: u16,
    /// The number of the reason (RFC 3463), such as `5.1.1`, when the server gives one.
    pub reason: Option<String>,
}

impl Reply {
    /// Whether the server says to try later.
    #[must_use]
    pub const fn is_for_now(&self) -> bool {
        self.code >= 400 && self.code < 500
    }

    /// Whether the server says no for good.
    #[must_use]
    pub const fn is_for_good(&self) -> bool {
        self.code >= 500 && self.code < 600
    }
}

/// An answer that is read line by line.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    code: Option<u16>,
    pub(crate) lines: Vec<String>,
}

/// What a line did to the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Heard {
    /// More lines come.
    More,
    /// It was the last one.
    Whole,
    /// It is no line of an answer.
    Nonsense,
}

impl Answer {
    pub(crate) fn add(&mut self, line: &str) -> Heard {
        let digits = line.get(..3).filter(|digits| digits.bytes().all(is_digit));
        let Some(code) = digits.and_then(|digits| digits.parse().ok()) else {
            return Heard::Nonsense;
        };
        let is_other = self.code.is_some_and(|before| before != code);
        if is_other || !(200..600).contains(&code) || self.lines.len() == MOST_LINES {
            return Heard::Nonsense;
        }
        self.code = Some(code);
        let rest = line.get(3..).unwrap_or_default();
        self.lines
            .push(rest.get(1..).unwrap_or_default().to_owned());
        match rest.as_bytes().first() {
            Some(b'-') => Heard::More,
            None | Some(b' ') => Heard::Whole,
            Some(_) => Heard::Nonsense,
        }
    }

    pub(crate) fn code(&self) -> u16 {
        self.code.unwrap_or_default()
    }

    pub(crate) fn reply(&self) -> Reply {
        let first = self.lines.first().and_then(|line| line.split(' ').next());
        let reason = first.filter(|word| is_reason(word));
        Reply {
            code: self.code(),
            reason: reason.map(str::to_owned),
        }
    }
}

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

fn is_reason(word: &str) -> bool {
    let parts: Vec<&str> = word.split('.').collect();
    let [class, subject, detail] = parts.as_slice() else {
        return false;
    };
    let is_number = |part: &&str| (1..=3).contains(&part.len()) && part.bytes().all(is_digit);
    ["2", "4", "5"].contains(class) && is_number(subject) && is_number(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[&str]) -> (Heard, Answer) {
        let mut answer = Answer::default();
        let mut last = Heard::More;
        for line in lines {
            assert_eq!(last, Heard::More, "a line after the end");
            last = answer.add(line);
        }
        (last, answer)
    }

    #[test]
    fn an_answer_ends_with_the_line_that_has_no_dash() {
        let (heard, answer) = read(&["250-mail.test", "250-AUTH PLAIN", "250 OK"]);
        assert_eq!(heard, Heard::Whole);
        assert_eq!((answer.code(), answer.lines.len()), (250, 3));
        assert_eq!(read(&["250-mail.test"]).0, Heard::More);
        assert_eq!(read(&["354"]).0, Heard::Whole);
    }

    #[test]
    fn a_reply_keeps_its_numbers_and_no_word() {
        let reply = |line| read(&[line]).1.reply();
        let refused = reply("550 5.1.1 <bo@example.com> is not known here");
        assert_eq!(refused.reason.as_deref(), Some("5.1.1"));
        assert!(refused.is_for_good() && !refused.is_for_now());
        assert!(!format!("{refused:?}").contains("bo@"));
        for line in ["450 later", "450 192.0.2.1 is busy", "450 4.7 later"] {
            assert_eq!(reply(line).reason, None, "{line}");
            assert!(reply(line).is_for_now());
        }
    }

    #[test]
    fn what_is_no_answer_is_told() {
        for lines in [
            &["HTTP/1.1 400 Bad Request"][..],
            &[""],
            &["25"],
            &["2x0 hello"],
            &["250_hello"],
            &["100 hello"],
            &["250-hello", "550 no"],
            &["é50 hello"],
        ] {
            assert_eq!(read(lines).0, Heard::Nonsense, "{lines:?}");
        }
        let endless = vec!["250-more"; MOST_LINES + 1];
        assert_eq!(read(&endless).0, Heard::Nonsense);
    }
}
