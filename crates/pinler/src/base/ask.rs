// SPDX-License-Identifier: Apache-2.0
//! Questions to the person: a key without showing it, and a yes before something that counts.

use std::io::{self, BufRead as _, IsTerminal as _};

use ever_pinler_core::secret::Secret;

use super::failure::{Failure, Kind, Outcome};
use super::screen::Screen;

/// The lengths of a key that servers take.
const KEY_LENGTHS: std::ops::RangeInclusive<usize> = 32..=512;

/// Reads a key: typed without showing it, or the first line of the standard input when that is no terminal.
pub(crate) fn key() -> Outcome<Secret> {
    let typed = if io::stdin().is_terminal() {
        rpassword::prompt_password("Key: ")
    } else {
        first_line()
    };
    let typed = typed.map_err(|_| no_key())?;
    checked_key(&typed)
}

fn first_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line)
}

/// The key in a text, when it can be one.
pub(crate) fn checked_key(typed: &str) -> Outcome<Secret> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(no_key());
    }
    let is_printable = typed.bytes().all(|byte| byte.is_ascii_graphic());
    if !is_printable || !KEY_LENGTHS.contains(&typed.len()) {
        return Err(Failure::usage("That is not a key of Pinler.")
            .next("Copy the whole key, from `pnl_` to its end, without spaces, and run `pinler login` again."));
    }
    Ok(Secret::new(typed))
}

fn no_key() -> Failure {
    Failure::new(Kind::SignedOut, "No key was given.")
        .next("Run `pinler login` and paste the key, or send it in: `pinler login < key.txt`.")
}

/// Asks for a yes. `has_agreed` is `--yes`; without it and without a person the answer is a refusal.
pub(crate) fn confirm(screen: &Screen, question: &str, has_agreed: bool) -> Outcome {
    if has_agreed {
        return Ok(());
    }
    if !Screen::can_ask() {
        return Err(Failure::new(Kind::Refused, question)
            .next("Nothing was done. Add `--yes` to agree where no person can answer.")
            .with("needsYes", true));
    }
    screen.say(&format!("{question} [y/N]"));
    let answer = first_line().unwrap_or_default();
    let answer = answer.trim().to_lowercase();
    if matches!(answer.as_str(), "y" | "yes") {
        return Ok(());
    }
    Err(Failure::new(Kind::Refused, "Nothing was done."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_taken_without_the_spaces_around_it() {
        let key = format!("pnl_{}", "a".repeat(43));
        let read = checked_key(&format!(" {key}\r\n")).expect("a key");
        assert_eq!(read.reveal(), key);
    }

    #[test]
    fn what_is_no_key_is_refused_and_not_repeated() {
        for typed in ["pnl_short", &"a b".repeat(20), &"ü".repeat(40)] {
            let failure = checked_key(typed).expect_err("no key");
            assert_eq!(failure.kind, Kind::Usage);
            assert!(!failure.message.contains(typed));
        }
        let nothing = checked_key("  ").expect_err("no key");
        assert_eq!(nothing.kind, Kind::SignedOut);
    }
}
