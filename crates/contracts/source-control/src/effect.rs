// SPDX-License-Identifier: Apache-2.0
//! What each operation does to the host. `resend` answers another question: making a branch twice does no harm, and
//! still it changes the host.

/// What an operation does to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// It only looks.
    Reads,
    /// It makes, changes or removes something.
    Changes,
}

/// The effect of an operation, by its name in the JSON form. A name that is not marked as a read here counts as a
/// change, so an operation the contract gets later never passes as a read by mistake.
#[must_use]
pub fn effect_of(operation: &str) -> Effect {
    match operation {
        "facts" | "file" | "head" | "exists" | "thread" | "mentions" | "identify"
        | "repository" | "branch-head" | "read-file" | "find-pull" | "pull-state"
        | "find-issue" | "people-around" | "counts" | "releases" => Effect::Reads,
        _ => Effect::Changes,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;
    use crate::SourceControl;

    #[test]
    fn every_operation_that_changes_the_host_is_marked_so() {
        let operations = <dyn SourceControl as Contract>::operations();
        let names = operations.iter().map(|one| one.name.as_str());
        let changes: Vec<&str> = names
            .filter(|name| effect_of(name) == Effect::Changes)
            .collect();
        let expected = [
            "fork",
            "ensure-branch",
            "write-file",
            "delete-file",
            "open-pull",
            "rename-pull",
            "open-issue",
        ];
        assert_eq!(changes, expected, "a new read is marked in effect_of");
        for one in operations {
            let is_repeatable = one.resend == Resend::Safe;
            let only_reads = effect_of(one.name.as_str()) == Effect::Reads;
            assert!(is_repeatable || !only_reads, "{}", one.name);
        }
        for unknown in ["merge-pull", "close-pull", ""] {
            assert_eq!(effect_of(unknown), Effect::Changes, "{unknown}");
        }
    }
}
