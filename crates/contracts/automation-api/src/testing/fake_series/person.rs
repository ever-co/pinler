// SPDX-License-Identifier: Apache-2.0
//! One person in a series.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::ContactId;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{LeaveReason, MERGED, PersonStands};

/// A mail that is queued.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line {
    pub(super) until: OffsetDateTime,
    pub(super) is_handed_over: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Person {
    pub(super) contact: ContactId,
    pub(super) stay: Uuid,
    /// The number of the mail they are at.
    pub(super) at: usize,
    /// When it is due.
    pub(super) due: OffsetDateTime,
    /// When the last one went out.
    pub(super) last_sent: Option<OffsetDateTime>,
    pub(super) line: Option<Line>,
    /// The mails they got.
    pub(super) got: BTreeSet<usize>,
    /// The mails of which nobody knows whether they got them.
    pub(super) not_known: BTreeSet<usize>,
    /// The mails that went to another id of theirs.
    had: BTreeSet<usize>,
    /// The mails they did not get, each with why.
    pub(super) missed: BTreeMap<usize, &'static str>,
    /// Where they stand when they are not inside.
    pub(super) out: Option<PersonStands>,
}

impl Person {
    /// Somebody who waits for the first mail.
    pub(super) const fn new(contact: ContactId, stay: Uuid, due: OffsetDateTime) -> Self {
        Self {
            contact,
            stay,
            at: 0,
            due,
            last_sent: None,
            line: None,
            got: BTreeSet::new(),
            not_known: BTreeSet::new(),
            had: BTreeSet::new(),
            missed: BTreeMap::new(),
            out: None,
        }
    }

    /// The second id of somebody who is in already.
    pub(super) fn came_as_another(self) -> Self {
        let code = MERGED.to_owned();
        Self {
            out: Some(PersonStands::NotIn { code }),
            ..self
        }
    }

    pub(super) const fn is_inside(&self) -> bool {
        self.out.is_none()
    }

    pub(super) const fn came_in(&self) -> bool {
        !matches!(self.out, Some(PersonStands::NotIn { .. }))
    }

    /// Whether this mail went to them, by any of their ids. One of which nobody knows counts as gone.
    pub(super) fn has(&self, number: usize) -> bool {
        let gone = [&self.got, &self.not_known, &self.had];
        gone.iter().any(|mails| mails.contains(&number))
    }

    /// Whether this is one of the stays that a merge looks at, and not one that ended in a merge before.
    pub(super) fn is_a_stay(&self) -> bool {
        let is_another =
            matches!(&self.out, Some(PersonStands::Left { code, .. }) if code == MERGED);
        self.came_in() && !is_another
    }

    /// Whether they are through, or left for a reason that counts for every id they have.
    pub(super) fn is_over_for_good(&self) -> bool {
        match &self.out {
            Some(PersonStands::Finished { .. }) => true,
            Some(PersonStands::Left { code, .. }) => LeaveReason::ALL
                .iter()
                .any(|reason| reason.code() == code && reason.counts_for_every_id()),
            _ => false,
        }
    }

    /// Goes on for both ids. What went to the other one went to them, and the later mail counts for the pause.
    pub(super) fn goes_on_for(&mut self, other: &Self, pause: Duration) {
        for mails in [&other.got, &other.not_known, &other.had] {
            self.had.extend(mails);
        }
        self.last_sent = self.last_sent.max(other.last_sent);
        let Some(last) = self.last_sent else {
            return;
        };
        self.due = self.due.max(last + pause);
        if let Some(line) = &mut self.line
            && !line.is_handed_over
        {
            line.until = line.until.max(last + pause);
        }
    }

    /// Whether the mail service has a mail to them, and nobody heard yet what became of it.
    pub(super) fn is_handed_over(&self) -> bool {
        self.line.is_some_and(|line| line.is_handed_over)
    }

    /// Whether a mail to them waits in the line.
    pub(super) fn is_in_line(&self) -> bool {
        self.line.is_some_and(|line| !line.is_handed_over)
    }

    /// Takes back the mail that waits in the line, and says whether there was one. What the mail service has stays there.
    pub(super) fn take_back(&mut self) -> bool {
        let waits = self.is_in_line();
        if waits {
            self.line = None;
        }
        waits
    }

    /// Ends their stay, and says whether a mail was taken back.
    pub(super) fn leaves(&mut self, code: &str, at: OffsetDateTime) -> bool {
        if !self.is_inside() {
            return false;
        }
        let code = code.to_owned();
        self.out = Some(PersonStands::Left { code, at });
        self.take_back()
    }
}
