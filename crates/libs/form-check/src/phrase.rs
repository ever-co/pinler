// SPDX-License-Identifier: Apache-2.0
//! Finds words in a text also when somebody tried to hide them: with accents, letters of another script that look the
//! same, digits for letters, signs nobody sees, or a gap after every letter.

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// A text, ready to be searched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// The words as they are written.
    plain: Vec<String>,
    /// The words with letters for what looks like them.
    unmasked: Vec<String>,
}

/// Phrases of one entry of a list. A phrase is one word or several that follow each other. A star at the beginning or the
/// end of a word stands for any more letters: `kreditkart*` finds `Kreditkartennummer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrases {
    phrases: Vec<Vec<Pattern>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pattern {
    letters: String,
    open_before: bool,
    open_after: bool,
}

impl Said {
    /// Reads a text.
    #[must_use]
    pub fn read(text: &str) -> Self {
        let folded = fold(text);
        let unmasked: String = folded.chars().map(looks_like).collect();
        Self {
            plain: words(&folded),
            unmasked: words(&unmasked),
        }
    }

    /// The same text without these phrases, so that a harmless one no longer counts.
    #[must_use]
    pub fn without(&self, phrases: &Phrases) -> Self {
        Self {
            plain: phrases.taken_out_of(&self.plain),
            unmasked: phrases.taken_out_of(&self.unmasked),
        }
    }

    /// Whether one of these phrases stands in it.
    #[must_use]
    pub fn has(&self, phrases: &Phrases) -> bool {
        phrases.place_in(&self.plain).is_some() || phrases.place_in(&self.unmasked).is_some()
    }

    /// Whether it is one of these phrases and nothing else.
    #[must_use]
    pub fn is_one_of(&self, phrases: &Phrases) -> bool {
        let is_whole = |words: &[String]| {
            let is_all =
                |phrase: &Vec<Pattern>| phrase.len() == words.len() && begin(words, phrase);
            phrases.phrases.iter().any(is_all)
        };
        is_whole(&self.plain) || is_whole(&self.unmasked)
    }
}

impl Phrases {
    /// Reads phrases, or returns the first that cannot be searched: an empty one, or one with a star in the middle.
    pub fn read<T: AsRef<str>>(phrases: &[T]) -> Result<Self, String> {
        let read = |phrase: &T| pattern_of(phrase.as_ref());
        let phrases = phrases.iter().map(read).collect::<Result<_, String>>()?;
        Ok(Self { phrases })
    }

    /// Those of them that do not stand in this text.
    #[must_use]
    pub fn missing_in(&self, said: &Said) -> Self {
        let is_missing = |phrase: &&Vec<Pattern>| {
            let stands_in = |words: &[String]| {
                let mut places = 0..words.len();
                places.any(|start| words.get(start..).is_some_and(|rest| begin(rest, phrase)))
            };
            !stands_in(&said.plain) && !stands_in(&said.unmasked)
        };
        let phrases = self.phrases.iter().filter(is_missing).cloned();
        Self {
            phrases: phrases.collect(),
        }
    }

    /// Where the first of them begins, and how many words it has.
    fn place_in(&self, words: &[String]) -> Option<(usize, usize)> {
        let begins = |start: usize| {
            let rest = words.get(start..)?;
            let found = self.phrases.iter().find(|phrase| begin(rest, phrase))?;
            Some((start, found.len()))
        };
        (0..words.len()).find_map(begins)
    }

    fn taken_out_of(&self, words: &[String]) -> Vec<String> {
        let mut words = words.to_vec();
        while let Some((start, count)) = self.place_in(&words) {
            // An empty word stays, so that what stood on both sides does not become a new phrase.
            words.splice(start..start + count, [String::new()]);
        }
        words
    }
}

fn begin(words: &[String], phrase: &[Pattern]) -> bool {
    words.len() >= phrase.len() && phrase.iter().zip(words).all(|(one, word)| one.finds(word))
}

impl Pattern {
    fn finds(&self, word: &str) -> bool {
        match (self.open_before, self.open_after) {
            (false, false) => word == self.letters,
            (false, true) => word.starts_with(&self.letters),
            (true, false) => word.ends_with(&self.letters),
            (true, true) => word.contains(&self.letters),
        }
    }
}

fn pattern_of(phrase: &str) -> Result<Vec<Pattern>, String> {
    let of_word = |word: &str| {
        let letters = word.strip_prefix('*').unwrap_or(word);
        let letters = letters.strip_suffix('*').unwrap_or(letters);
        let folded = fold(letters);
        let is_word = !folded.is_empty() && folded.chars().all(char::is_alphanumeric);
        is_word.then(|| Pattern {
            letters: folded,
            open_before: word.starts_with('*'),
            open_after: word.ends_with('*') && word.len() > 1,
        })
    };
    let words: Option<Vec<Pattern>> = phrase.split_whitespace().map(of_word).collect();
    let words = words.filter(|words| !words.is_empty());
    words.ok_or_else(|| format!("`{phrase}` cannot be searched"))
}

/// Small letters without accents and without signs nobody sees.
fn fold(text: &str) -> String {
    let is_kept = |sign: &char| {
        let takes_no_place = matches!(
            sign.general_category(),
            GeneralCategory::NonspacingMark
                | GeneralCategory::EnclosingMark
                | GeneralCategory::Format
        );
        // The line that makes an Arabic word longer.
        !takes_no_place && *sign != '\u{640}'
    };
    let signs = text.nfkd().filter(is_kept);
    let small = signs.flat_map(char::to_lowercase).filter(is_kept);
    let mut folded = String::with_capacity(text.len());
    for sign in small {
        match sign {
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            'ł' => folded.push('l'),
            'ø' => folded.push('o'),
            'đ' | 'ð' => folded.push('d'),
            'ı' => folded.push('i'),
            'ى' => folded.push('ي'),
            'ة' => folded.push('ه'),
            _ => folded.push(sign),
        }
    }
    folded
}

/// The Latin letter a sign can stand for.
fn looks_like(sign: char) -> char {
    match sign {
        'а' | 'α' | '@' | '4' => 'a',
        'в' | 'β' | '8' => 'b',
        'с' | 'ϲ' => 'c',
        'ԁ' => 'd',
        'е' | 'ε' | '3' | '€' => 'e',
        'һ' | 'н' => 'h',
        'і' | 'ι' | '1' | '!' | '|' => 'i',
        'ј' => 'j',
        'к' | 'κ' => 'k',
        'ӏ' => 'l',
        'м' => 'm',
        'ո' => 'n',
        'о' | 'ο' | 'σ' | '0' => 'o',
        'р' | 'ρ' => 'p',
        'ԛ' => 'q',
        'ѕ' | '$' | '5' => 's',
        'т' | 'τ' | '7' => 't',
        'υ' => 'u',
        'ν' | 'ѵ' => 'v',
        'ԝ' | 'ω' => 'w',
        'х' | 'χ' => 'x',
        'у' | 'γ' => 'y',
        _ => sign,
    }
}

/// The words of a text. Letters that stand alone, three or more after each other, are one word.
fn words(text: &str) -> Vec<String> {
    let parts = text.split(|sign: char| !sign.is_alphanumeric());
    let mut words: Vec<String> = Vec::new();
    let mut alone: Vec<&str> = Vec::new();
    for part in parts.filter(|part| !part.is_empty()) {
        if part.chars().nth(1).is_none() {
            alone.push(part);
            continue;
        }
        join(&mut words, &mut alone);
        words.push(part.to_owned());
    }
    join(&mut words, &mut alone);
    words
}

fn join(words: &mut Vec<String>, alone: &mut Vec<&str>) {
    if alone.len() >= 3 {
        words.push(alone.concat());
    } else {
        words.extend(alone.iter().map(|&one| one.to_owned()));
    }
    alone.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(phrase: &str, text: &str) -> bool {
        let phrases = Phrases::read(&[phrase]).expect("a phrase");
        Said::read(text).has(&phrases)
    }

    #[test]
    fn a_word_is_found_whole_unless_a_star_opens_it() {
        assert!(finds("pin", "Your PIN, please"));
        assert!(!finds("pin", "Pinler"));
        assert!(finds("kreditkart*", "Ihre Kreditkartennummer"));
        assert!(finds("*passwort", "Kundenpasswort"));
        assert!(finds("*wort*", "Passwortes"));
        assert!(finds("card number", "Card-Number"));
        assert!(!finds("card number", "number of the card"));
    }

    #[test]
    fn a_hidden_word_is_found() {
        let masked = [
            "p a s s w o r d",
            "P.A.S.S.W.O.R.D",
            "pa$$w0rd",
            "P\u{e4}ssw\u{f6}rd",
            "pass\u{200b}word",
            "\u{440}\u{430}ssword",
            "\u{ff50}\u{ff41}\u{ff53}\u{ff53}word",
            "pass\u{ad}word",
        ];
        for text in masked {
            assert!(finds("password", text), "{text}");
        }
    }

    #[test]
    fn a_harmless_phrase_is_taken_out_and_joins_nothing() {
        let harmless = Phrases::read(&["password manager"]).expect("phrases");
        let never = Phrases::read(&["password", "your choice"]).expect("phrases");
        let left = |text: &str| Said::read(text).without(&harmless).has(&never);
        assert!(!left("Which password manager do you use?"));
        assert!(left("Password manager and password"));
        assert!(!left("Your password manager choice"));
    }

    #[test]
    fn a_phrase_that_stands_in_a_text_takes_no_other_with_it() {
        let both = Phrases::read(&["fast loan", "easy money"]).expect("phrases");
        let left = both.missing_in(&Said::read("Ask for a fast l0an"));
        assert!(!Said::read("a fast loan").has(&left));
        assert!(Said::read("easy money").has(&left));
    }

    #[test]
    fn words_of_other_scripts_are_read() {
        assert!(finds("كلمه المرور", "كلمة المرور"));
        assert!(finds("*סיסמ*", "הסיסמה שלך"));
        assert!(finds("haslo", "Hasło"));
    }

    #[test]
    fn a_phrase_that_cannot_be_searched_is_refused() {
        for phrase in ["", " ", "*", "pass*word", "a-b"] {
            assert!(Phrases::read(&[phrase]).is_err(), "{phrase}");
        }
    }
}
