// SPDX-License-Identifier: Apache-2.0
//! What is wrong with a written text, each with its line.

/// One thing that is wrong. The sentence goes on after the place, as in "Line 12 holds HTML."
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Fault {
    pub line: usize,
    pub sentence: String,
}

pub(super) fn fault(line: usize, sentence: impl Into<String>) -> Fault {
    Fault {
        line,
        sentence: sentence.into(),
    }
}
