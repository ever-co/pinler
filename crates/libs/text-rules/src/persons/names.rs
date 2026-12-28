// SPDX-License-Identifier: Apache-2.0
//! Names of persons: where they begin, how far they go, and where they stand again.

use std::collections::HashSet;
use std::ops::{Range, RangeInclusive};
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

static FIRST_NAMES: LazyLock<HashSet<&str>> =
    LazyLock::new(|| include_str!("first-names.txt").split_whitespace().collect());
/// First names that are a word, a month or a place too. They need something beside them.
static WORDS_TOO: LazyLock<HashSet<&str>> =
    LazyLock::new(|| include_str!("words-too.txt").split_whitespace().collect());

/// The most names that a source can tell beside one text.
const MOST_KNOWN: usize = 100;

const TITLES: &[&str] = &[
    "mr",
    "mrs",
    "ms",
    "dr",
    "prof",
    "professor",
    "herr",
    "herrn",
    "frau",
    "sr",
    "sra",
    "srta",
    "dra",
    "dona",
    "eng",
];
/// Titles that are written small.
const SMALL_TITLES: &[&str] = &["senor", "senora", "don", "dona", "senhor", "senhora"];
const PARTICLES: &[&str] = &[
    "von", "van", "de", "der", "den", "del", "della", "da", "di", "dos", "la", "le", "zu", "ter",
    "bin", "ibn", "al", "el", "do", "das",
];
/// Directly before a name, with a space or a colon.
const BEFORE: &[&str] = &[
    "name is",
    "name ist",
    "nombre es",
    "me llamo",
    "ich hei\u{df}e",
    "ich heisse",
    "posted by",
    "written by",
    "geschrieben von",
    "escrito por",
    "ask for",
    "fragt nach",
    "pregunta por",
    "attn",
    "cc",
    "chamo-me",
    "nome e",
    "publicado por",
    "pergunta por",
    "pergunte por",
    "perguntem por",
    "fala com o",
];
/// Before a name with a colon.
const BEFORE_COLON: &[&str] = &[
    "contact",
    "kontakt",
    "contacto",
    "ansprechpartner",
    "ansprechpartnerin",
    "author",
    "autor",
    "autorin",
    "autora",
    "contato",
];
const GREETINGS: &[&str] = &[
    "hi", "hey", "hello", "hallo", "hola", "dear", "liebe", "lieber", "servus", "moin", "querido",
    "querida", "estimado", "estimada", "ola", "oi", "caro", "cara", "prezado", "prezada",
];
/// Behind these a name ends the sentence or the text.
const CLOSINGS: &[&str] = &[
    "regards",
    "cheers",
    "sincerely",
    "yours",
    "thanks",
    "you",
    "thx",
    "gru\u{df}",
    "gru\u{df}e",
    "gru\u{df}en",
    "gruss",
    "grusse",
    "grussen",
    "danke",
    "lg",
    "vg",
    "mfg",
    "saludos",
    "saludo",
    "gracias",
    "atentamente",
    "abrazo",
    "cordialmente",
    "besos",
    "obrigado",
    "obrigada",
    "cumprimentos",
    "abraco",
    "abracos",
    "atenciosamente",
    "beijinhos",
    "beijos",
    "saudacoes",
];
/// `my colleague Aisha`.
const RELATIONS: &[&str] = &[
    "colleague",
    "coworker",
    "friend",
    "brother",
    "sister",
    "wife",
    "husband",
    "boss",
    "chef",
    "landlord",
    "landlady",
    "neighbour",
    "neighbor",
    "son",
    "daughter",
    "father",
    "mother",
    "kollege",
    "kollegin",
    "freund",
    "freundin",
    "bruder",
    "schwester",
    "mann",
    "chefin",
    "vermieter",
    "vermieterin",
    "casero",
    "casera",
    "senhorio",
    "nachbar",
    "nachbarin",
    "sohn",
    "tochter",
    "vater",
    "mutter",
    "koch",
    "kochin",
    "companero",
    "companera",
    "amigo",
    "amiga",
    "hermano",
    "hermana",
    "marido",
    "mujer",
    "jefe",
    "jefa",
    "vecino",
    "vecina",
    "hijo",
    "hija",
    "cocinera",
    "colega",
    "irmao",
    "irma",
    "mulher",
    "chefe",
    "vizinho",
    "vizinha",
    "filho",
    "filha",
    "cozinheiro",
    "cozinheira",
    "cocinero",
];
/// Behind these two words with capitals are a name.
const MET: &[&str] = &[
    "spoke to",
    "spoke with",
    "talked to",
    "talked with",
    "heard from",
    "have met",
    "i met",
    "ask",
    "asked",
    "frag",
    "fragt",
    "pregunta a",
    "pergunta a",
    "pergunte a",
    "gesprochen mit",
    "hable con",
    "hablado con",
    "conoce a",
    "conoci a",
    "falei com",
    "falar com",
];
/// Behind these words two words with capitals are a name, when it is a relation that they speak of: `my boss is`.
const IS: &[&str] = &["is", "ist", "es", "e"];
/// `Hi, Anna here`
const HERE: &[&str] = &["here", "hier", "aqui"];
/// `Anna and I`
const AND_I: &[(&str, &str)] = &[("and", "i"), ("und", "ich"), ("y", "yo"), ("e", "eu")];
/// Behind these a name that is a word too is a name.
const I_AM: &[&str] = &[
    "i'm",
    "i\u{2019}m",
    "i am",
    "this is",
    "ich bin",
    "soy",
    "sou",
    "sou o",
    "sou a",
    "eu sou",
];
/// Behind two words with capitals.
const SAYS: &[&str] = &[
    "says",
    "said",
    "writes",
    "wrote",
    "told",
    "asked",
    "answered",
    "thinks",
    "sagt",
    "sagte",
    "schreibt",
    "schrieb",
    "meint",
    "meinte",
    "fragt",
    "fragte",
    "erzahlt",
    "dice",
    "dijo",
    "escribe",
    "escribio",
    "pregunta",
    "cuenta",
    "conto",
    "disse",
    "diz",
    "escreveu",
    "escreve",
    "perguntou",
    "contou",
    "respondeu",
];
/// Words with a capital that are no name.
const NO_NAMES: &[&str] = &[
    "all",
    "team",
    "everyone",
    "everybody",
    "folks",
    "friends",
    "community",
    "world",
    "sir",
    "madam",
    "support",
    "customer",
    "customers",
    "colleagues",
    "there",
    "gru\u{df}e",
    "gru\u{df}en",
    "grusse",
    "grussen",
    "kollegen",
    "kolleginnen",
    "freunde",
    "leute",
    "leser",
    "kunden",
    "kundin",
    "kunde",
    "gemeinde",
    "alle",
    "zusammen",
    "damen",
    "herren",
    "forum",
    "amigos",
    "amigas",
    "todos",
    "todas",
    "equipo",
    "companeros",
    "clientes",
    "the",
    "a",
    "an",
    "my",
    "our",
    "your",
    "this",
    "that",
    "i",
    "we",
    "der",
    "die",
    "das",
    "ein",
    "eine",
    "mein",
    "meine",
    "unser",
    "unsere",
    "ich",
    "wir",
    "el",
    "la",
    "los",
    "las",
    "un",
    "una",
    "mi",
    "nuestro",
    "nuestra",
    "yo",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "montag",
    "dienstag",
    "mittwoch",
    "donnerstag",
    "freitag",
    "samstag",
    "sonntag",
    "it",
    "he",
    "she",
    "pessoal",
    "malta",
    "equipa",
    "equipe",
    "o",
    "os",
    "as",
    "um",
    "uma",
    "meu",
    "minha",
    "nosso",
    "nossa",
    "eu",
    "lunes",
    "martes",
    "jueves",
    "viernes",
    "segunda",
    "quarta",
    "quinta",
    "sexta",
];

/// A name has at most so many titles, and so many words.
const MOST_TITLES: usize = 4;
const MOST_WORDS: usize = 8;

struct Word<'a> {
    text: &'a str,
    /// In small letters, without accents.
    key: String,
    from: usize,
    to: usize,
}

struct Reader<'a> {
    text: &'a str,
    words: Vec<Word<'a>>,
}

pub(super) fn find(text: &str, known: &[&str]) -> Vec<Range<usize>> {
    let reader = Reader {
        text,
        words: words(text),
    };
    let mut names: Vec<RangeInclusive<usize>> = Vec::new();
    let mut place = 0;
    while place < reader.words.len() {
        if let Some(name) = reader.name_at(place) {
            place = *name.end();
            names.push(name);
        }
        place += 1;
    }
    names.extend(reader.signature());

    // Whoever is named in full once is called by the last name later.
    let mut again: HashSet<String> = HashSet::new();
    for name in names.iter().filter(|name| name.end() > name.start()) {
        again.insert(reader.words[*name.end()].key.clone());
    }
    for name in known.iter().take(MOST_KNOWN) {
        let parts = words(name).into_iter().take(MOST_WORDS);
        let parts: Vec<String> = parts.map(|word| word.key).collect();
        names.extend(reader.places_of(&parts));
        again.extend(parts);
    }
    again.retain(|part| part.chars().count() > 2 && !is_word(part));
    names.extend((0..reader.words.len()).filter_map(|place| {
        let is_again = reader.is_capital(place) && again.contains(&reader.words[place].key);
        is_again.then_some(place..=place)
    }));
    let range = |name: RangeInclusive<usize>| {
        reader.words[*name.start()].from..reader.words[*name.end()].to
    };
    names.into_iter().map(range).collect()
}

/// Whether this is no name, or a word as well as a name.
fn is_word(key: &str) -> bool {
    NO_NAMES.contains(&key) || PARTICLES.contains(&key) || WORDS_TOO.contains(key)
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut signs = text.char_indices().peekable();
    while let Some((from, sign)) = signs.next() {
        if !sign.is_alphabetic() {
            continue;
        }
        let mut to = from + sign.len_utf8();
        while let Some((place, sign)) = signs.peek().copied() {
            let after = &text[place + sign.len_utf8()..];
            let is_inside =
                sign.is_alphanumeric() || is_combining_mark(sign) || joins_word(sign, after);
            if !is_inside {
                break;
            }
            to = place + sign.len_utf8();
            signs.next();
        }
        let text = &text[from..to];
        words.push(Word {
            text,
            key: key(text),
            from,
            to,
        });
    }
    words
}

/// `O'Neill` and `Hans-Peter` are one word, and the `'s` of `Anna's` stands behind it.
fn joins_word(sign: char, after: &str) -> bool {
    let mut after = after.chars();
    let next = after.next();
    let is_owner = next == Some('s') && !after.next().is_some_and(char::is_alphanumeric);
    match sign {
        '-' | '\u{2011}' => next.is_some_and(char::is_alphabetic),
        '\'' | '\u{2019}' => next.is_some_and(char::is_alphabetic) && !is_owner,
        _ => false,
    }
}

fn key(word: &str) -> String {
    let plain = word.nfd().filter(|sign| !is_combining_mark(*sign));
    plain.flat_map(char::to_lowercase).collect()
}

impl Reader<'_> {
    /// The words of the name that begins here.
    fn name_at(&self, place: usize) -> Option<RangeInclusive<usize>> {
        if let Some(first) = self.behind_titles(place) {
            return Some(place..=self.end_of(first));
        }
        if !self.is_capital(place) || NO_NAMES.contains(&self.words[place].key.as_str()) {
            return None;
        }
        let key = &self.words[place].key;
        let first = key.split(['-', '\u{2011}']).next().unwrap_or_default();
        let last = self.end_of(place);
        let is_word_too = WORDS_TOO.contains(first);
        let is_first_name = FIRST_NAMES.contains(first) || is_word_too;
        let has_more = last > place;
        let is_name = (is_first_name
            && (!is_word_too || has_more || self.follows(place, I_AM, &[" "])))
            || self.is_introduced(place, last)
            || (has_more && self.follows(place, MET, &[" "]))
            || (has_more && self.is_followed_by_says(last))
            || (has_more && self.is_relation(place))
            || self.speaks_of_itself(place, last);
        is_name.then_some(place..=last)
    }

    /// The word behind one title or more, when it can be a name.
    fn behind_titles(&self, place: usize) -> Option<usize> {
        let mut at = place;
        while at < place + MOST_TITLES
            && self.is_title(at)
            && matches!(self.gap(at), " " | ". " | "\u{a0}" | ".\u{a0}")
        {
            at += 1;
        }
        (at > place && self.is_capital(at) && !NO_NAMES.contains(&self.words[at].key.as_str()))
            .then_some(at)
    }

    fn is_title(&self, place: usize) -> bool {
        self.words.get(place).is_some_and(|word| {
            let key = word.key.as_str();
            SMALL_TITLES.contains(&key) || (self.is_capital(place) && TITLES.contains(&key))
        })
    }

    /// Whether a greeting, a signature or something like "my colleague" stands before it.
    fn is_introduced(&self, place: usize, last: usize) -> bool {
        if self.follows(place, BEFORE, &[" ", ": "])
            || self.follows(place, BEFORE_COLON, &[": "])
            || self.follows(place, RELATIONS, &[" "])
        {
            return true;
        }
        if self.follows(place, GREETINGS, &[" "]) {
            // `Ich liebe Rondo` greets nobody.
            return self.is_capital(place - 1) || !self.words[place - 1].key.starts_with("lieb");
        }
        let gap = place.checked_sub(1).map(|before| self.gap(before));
        let is_closed = gap.is_some_and(|gap| matches!(gap.trim(), "" | ","));
        let rest = &self.text[self.words[last].to..];
        let ends = rest.is_empty() || rest.starts_with([',', '.', '!', ')', '\n', '\r']);
        is_closed && ends && CLOSINGS.contains(&self.words[place - 1].key.as_str())
    }

    /// `My landlord is` stands before it.
    fn is_relation(&self, place: usize) -> bool {
        self.follows(place, IS, &[" "]) && self.follows(place - 1, RELATIONS, &[" "])
    }

    /// `Hi, Anna here` or, at the start of a sentence, `Anna and I`.
    fn speaks_of_itself(&self, place: usize, last: usize) -> bool {
        let key = |ahead: usize| {
            let word = self.words.get(last + ahead);
            word.filter(|_| self.gap(last + ahead - 1) == " ")
                .map_or("", |word| word.key.as_str())
        };
        let before = place.checked_sub(1);
        let begins = before.is_none_or(|before| self.gap(before) != " ");
        let is_here = HERE.contains(&key(1)) && self.follows(place, GREETINGS, &[", ", " "]);
        is_here || (begins && AND_I.contains(&(key(1), key(2))))
    }

    fn is_followed_by_says(&self, last: usize) -> bool {
        let next = self.words.get(last + 1);
        self.gap(last) == " " && next.is_some_and(|word| SAYS.contains(&word.key.as_str()))
    }

    /// Whether one of these, of one or two words, stands before a word with one of these gaps.
    fn follows(&self, place: usize, before: &[&str], gaps: &[&str]) -> bool {
        let Some(last) = place
            .checked_sub(1)
            .filter(|last| gaps.contains(&self.gap(*last)))
        else {
            return false;
        };
        let word = self.words[last].key.as_str();
        let two = last
            .checked_sub(1)
            .filter(|first| self.gap(*first) == " ")
            .map(|first| format!("{} {word}", self.words[first].key));
        before.contains(&word) || two.is_some_and(|two| before.contains(&two.as_str()))
    }

    /// The last word of a name that begins here: at most three more, and `van der` before one.
    fn end_of(&self, first: usize) -> usize {
        let mut last = first;
        for _ in 0..3 {
            let is_initial = self.words[last].text.chars().count() == 1;
            let mut next = last;
            while next < last + 3 {
                let gap = self.gap(next);
                let is_joined =
                    matches!(gap, " " | "\u{a0}") || (is_initial && next == last && gap == ". ");
                let is_word = self.words.get(next + 1);
                if !is_joined || is_word.is_none() {
                    return last;
                }
                next += 1;
                if !PARTICLES.contains(&self.words[next].text) {
                    break;
                }
            }
            if !self.is_last_name(next, first) {
                return last;
            }
            last = next;
        }
        last
    }

    fn is_last_name(&self, place: usize, first: usize) -> bool {
        let word = &self.words[place];
        let is_loud = |place: usize| {
            let text = self.words[place].text;
            text.chars().count() > 1 && !text.contains(char::is_lowercase)
        };
        let is_initial = word.text.chars().count() == 1;
        self.is_capital(place)
            && !NO_NAMES.contains(&word.key.as_str())
            && (!is_initial || self.gap(place) == ". ")
            && (!is_loud(place) || is_loud(first))
    }

    /// The last line, when it is a dash and up to three words with capitals.
    fn signature(&self) -> Option<RangeInclusive<usize>> {
        let text = self.text.trim_end();
        let from = text.rfind('\n').map_or(0, |line| line + 1);
        let line = text[from..].trim_start();
        if !line.starts_with(['-', '\u{2013}', '\u{2014}', '~']) {
            return None;
        }
        let first = self.words.partition_point(|word| word.from < from);
        let words = first..self.words.len();
        let is_name = (1..=3).contains(&words.len())
            && words.clone().all(|place| self.is_capital(place))
            && !line.contains(|sign: char| sign.is_ascii_digit() || ".!?:,".contains(sign));
        is_name.then(|| first..=self.words.len() - 1)
    }

    /// Where a name that the source told stands. One plain word counts only with a capital or a digit in it.
    fn places_of(&self, parts: &[String]) -> Vec<RangeInclusive<usize>> {
        let length = parts.iter().map(|part| part.chars().count()).sum::<usize>();
        if length < 3 {
            return Vec::new();
        }
        let is_at = |place: &usize| {
            let words = self.words.get(*place..*place + parts.len());
            words.is_some_and(|words| {
                words
                    .iter()
                    .zip(parts)
                    .all(|(word, part)| word.key == *part)
            })
        };
        let last = parts.len() - 1;
        let places = (0..self.words.len()).filter(is_at);
        places.map(|place| place..=place + last).collect()
    }

    fn is_capital(&self, place: usize) -> bool {
        let word = self.words.get(place);
        word.is_some_and(|word| word.text.starts_with(char::is_uppercase))
    }

    /// What stands between a word and the next one, or behind the last one.
    fn gap(&self, place: usize) -> &str {
        let from = self
            .words
            .get(place)
            .map_or(self.text.len(), |word| word.to);
        let to = self
            .words
            .get(place + 1)
            .map_or(self.text.len(), |word| word.from);
        &self.text[from..to]
    }
}
