// SPDX-License-Identifier: Apache-2.0
//! Names of templates: which are the same to a reader, and the next one that is free.

use std::collections::HashSet;

/// The longest name, in characters.
const LONGEST: usize = 120;

/// A name without what a reader does not tell apart: capitals, and spaces more than one.
pub(crate) fn name_key(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The name itself when nothing has it, else the first of "Launch 2", "Launch 3" and so on that is free. `taken` holds
/// the keys of the names in use, and the new one is put to them.
pub(crate) fn free_name(name: &str, taken: &mut HashSet<String>) -> String {
    let mut wanted = name.to_owned();
    let mut number = 2_u32;
    while !taken.insert(name_key(&wanted)) {
        let ending = format!(" {number}");
        let beginning: String = name.chars().take(LONGEST - ending.len()).collect();
        wanted = beginning.trim_end().to_owned() + &ending;
        number += 1;
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_gets_the_next_free_number() {
        let mut taken: HashSet<String> = ["launch", "launch 2"].map(str::to_owned).into();
        assert_eq!(free_name("Spring", &mut taken), "Spring");
        assert_eq!(free_name("SPRING", &mut taken), "SPRING 2");
        assert_eq!(free_name("Launch", &mut taken), "Launch 3");
        assert_eq!(free_name("LAUNCH  2", &mut taken), "LAUNCH  2 2");
    }

    #[test]
    fn a_long_name_makes_room_for_its_number() {
        let long = "\u{1f33b}".repeat(LONGEST);
        let mut taken = HashSet::from([name_key(&long)]);
        let copy = free_name(&long, &mut taken);
        assert!(copy.ends_with(" 2"), "{copy}");
        assert_eq!(copy.chars().count(), LONGEST);
    }
}
