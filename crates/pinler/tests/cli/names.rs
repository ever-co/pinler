// SPDX-License-Identifier: Apache-2.0
//! `ever-pinler` is `pinler` under its full name.

use std::process::Command;

fn answer(program: &str, words: &[&str]) -> (Option<i32>, String) {
    let ran = Command::new(program)
        .args(words)
        .env("NO_COLOR", "1")
        .output()
        .expect("the program starts");
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    (ran.status.code(), said)
}

#[test]
fn both_names_run_the_same_program() {
    let short = env!("CARGO_BIN_EXE_pinler");
    let full = env!("CARGO_BIN_EXE_ever-pinler");
    for words in [["--version"], ["--help"]] {
        let (code, said) = answer(full, &words);
        assert_eq!(code, Some(0), "{said}");
        assert_eq!(answer(short, &words), (code, said));
    }
    assert_eq!(answer(full, &["no-such-command"]).0, Some(2));
}
