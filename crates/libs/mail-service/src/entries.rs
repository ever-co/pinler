// SPDX-License-Identifier: Apache-2.0
//! What stands in a proven request of a service.

use std::collections::HashSet;

use ever_pinler_mail_sender_api::{CallbackRead, CallbackReply, Report};

/// What one entry of a proven request says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A report about a mail.
    Report(Report),
    /// Something that is known and is no report: an open, a link, a mail that was only taken.
    NoReport,
    /// Something that may have been a report: a part of it is missing, or nobody here knows its kind. The service would
    /// tell it the same way again, so it is counted and not refused.
    LeftOut,
}

impl From<Option<Report>> for Entry {
    fn from(report: Option<Report>) -> Self {
        report.map_or(Self::LeftOut, Self::Report)
    }
}

/// The answer to a proven request with these entries. A report that stands in it twice counts once.
#[must_use]
pub fn read_of(entries: impl IntoIterator<Item = Entry>) -> CallbackRead {
    let mut read = CallbackRead {
        reports: Vec::new(),
        left_out: 0,
        mails: Vec::new(),
        counts_once: None,
        reply: CallbackReply::default(),
    };
    let mut seen = HashSet::new();
    for entry in entries {
        match entry {
            Entry::Report(report) if seen.insert(report.id.as_str().to_owned()) => {
                read.reports.push(report);
            }
            Entry::LeftOut => read.left_out = read.left_out.saturating_add(1),
            Entry::Report(_) | Entry::NoReport => {}
        }
    }
    read
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_sender_api::{About, ReportId, ReportKind, ServiceId};
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    fn report(id: &str) -> Report {
        Report {
            id: ReportId::new(id).expect("an id"),
            about: About::ServiceId(ServiceId::new("m-1").expect("a mail")),
            kind: ReportKind::BouncedForGood,
            is_final: true,
            code: None,
            at: TEST_NOW,
        }
    }

    #[test]
    fn what_cannot_be_used_is_counted_and_an_open_is_not() {
        let entries = [
            Entry::from(Some(report("1"))),
            Entry::NoReport,
            Entry::from(None),
            Entry::from(Some(report("1"))),
            Entry::from(Some(report("2"))),
            Entry::LeftOut,
        ];
        let read = read_of(entries);
        assert_eq!(read.reports, [report("1"), report("2")]);
        assert_eq!((read.left_out, read.reply.status), (2, 200));
    }
}
