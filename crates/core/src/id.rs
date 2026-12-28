// SPDX-License-Identifier: Apache-2.0
//! Ids: version 7 UUIDs, which sort by the time they were made. They always come from the server, never from a default
//! of the database.

use uuid::Uuid;

/// Where new ids come from. Tests hand in their own.
pub trait IdGenerator: Send + Sync {
    /// A new id, later than every one before it.
    fn next(&self) -> Uuid;
}

/// The generator of a running server.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemIds;

impl IdGenerator for SystemIds {
    #[expect(clippy::disallowed_methods, reason = "the one place that makes an id")]
    fn next(&self) -> Uuid {
        Uuid::now_v7()
    }
}

/// Makes the type of an id. The crate that uses it needs `schemars`, `serde` and `uuid`.
///
/// ```
/// ever_pinler_core::id_type!(
///     /// A note.
///     NoteId
/// );
/// # let id = NoteId(uuid::Uuid::nil());
/// assert_eq!(id.to_string(), "00000000-0000-0000-0000-000000000000");
/// ```
#[macro_export]
macro_rules! id_type {
    (@plain $(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            ::serde::Serialize,
            ::serde::Deserialize,
            ::schemars::JsonSchema,
        )]
        #[serde(transparent)]
        pub struct $name(pub ::uuid::Uuid);

        impl $name {
            /// The plain id, as a column holds it.
            #[must_use]
            pub const fn uuid(self) -> ::uuid::Uuid {
                self.0
            }
        }

        impl From<::uuid::Uuid> for $name {
            fn from(id: ::uuid::Uuid) -> Self {
                Self(id)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
    ($(#[$meta:meta])* $name:ident) => {
        $crate::id_type!(@plain $(#[$meta])* $name);

        impl $name {
            /// A new id from the generator.
            #[must_use]
            pub fn new(ids: &dyn $crate::id::IdGenerator) -> Self {
                Self(ids.next())
            }
        }
    };
}

id_type!(
    /// A workspace: the row of the host's list every other table points at.
    WorkspaceId
);
id_type!(
    /// A person with an account, or a visitor.
    PersonId
);
id_type!(
    /// An access key.
    KeyId
);
id_type!(
    /// An assistant a person set up.
    AssistantId
);
id_type!(
    /// One run in which an assistant works, or a model does without one.
    AssistantRunId
);
id_type!(
    /// A background job.
    JobId
);
id_type!(
    /// An event. Consumers and receivers of webhooks use it to notice a second delivery.
    EventId
);
id_type!(
    /// One call of a contract. A repeated call carries the same id, so the other side can notice it.
    CallId
);
id_type!(
    @plain
    /// Somebody a workspace knows or may write to. On screens this is a person; [`PersonId`] is somebody who signs in.
    ///
    /// The module that keeps these people makes the ids at random. An id from an [`IdGenerator`] holds the moment it was
    /// made, which would tell a project since when another one has known the address.
    ContactId
);

/// The mark of a [`ContactId`], for a row that never changes. Such a row stays when the person is erased, and then nothing
/// leads from the mark back to them. Whoever knows the id can still ask whether the row is about them.
///
/// Somebody who became one with others has more ids, so a row is looked for with the marks of all of them.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
pub struct PersonMark(Uuid);

impl PersonMark {
    /// What this mark is made with, so that it is equal to no other id made from the same person.
    const MADE_WITH: Uuid = Uuid::from_u128(0x5ad0_c3f1_6b7e_4c52_9a41_e6d2_0b9f_7c38);

    /// The mark of this person.
    #[must_use]
    pub fn of(contact: ContactId) -> Self {
        Self(Uuid::new_v5(&Self::MADE_WITH, contact.0.as_bytes()))
    }

    /// The mark as a column holds it.
    #[must_use]
    pub const fn uuid(self) -> Uuid {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows with marks are kept, so the mark of a person never changes.
    #[test]
    fn the_mark_of_a_person_stays_and_does_not_say_who() {
        let [ines, tom] = [1, 2].map(|id| ContactId(Uuid::from_u128(id)));
        let mark = serde_json::to_value(PersonMark::of(ines)).expect("JSON");
        assert_eq!(mark, "da09d627-4a88-578f-b072-64e8574e7e71");
        assert_eq!(mark, serde_json::json!(PersonMark::of(ines).uuid()));
        assert_ne!(PersonMark::of(ines), PersonMark::of(tom));
        assert_ne!(mark, serde_json::json!(ines));
    }

    #[test]
    fn ids_sort_by_the_time_they_were_made() {
        let first = SystemIds.next();
        let second = SystemIds.next();
        assert_eq!(first.get_version_num(), 7);
        assert!(first <= second);
    }

    #[test]
    fn an_id_is_plain_text_in_json() {
        let id = WorkspaceId(Uuid::nil());
        let text = serde_json::to_string(&id).expect("an id");
        assert_eq!(text, "\"00000000-0000-0000-0000-000000000000\"");
    }
}
