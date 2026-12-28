// SPDX-License-Identifier: Apache-2.0
//! The time in which something was read, out of several pieces.

use ever_pinler_inbox_api::ReadSpan;

/// The last time without a gap. What came in while nobody read is not known, so a span never reaches over that.
pub(crate) fn last_span(mut spans: Vec<ReadSpan>) -> Option<ReadSpan> {
    spans.sort_by_key(|span| span.since);
    let mut last: Option<ReadSpan> = None;
    for span in spans {
        last = Some(match last {
            Some(before) if span.since <= before.until => ReadSpan {
                since: before.since,
                until: before.until.max(span.until),
            },
            _ => span,
        });
    }
    last
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::TEST_NOW;
    use time::Duration;

    use super::*;

    fn span(since: i64, until: i64) -> ReadSpan {
        ReadSpan {
            since: TEST_NOW + Duration::hours(since),
            until: TEST_NOW + Duration::hours(until),
        }
    }

    #[test]
    fn a_span_never_reaches_over_a_gap() {
        let table = [
            (vec![], None),
            (vec![span(1, 5)], Some(span(1, 5))),
            (vec![span(4, 9), span(1, 5)], Some(span(1, 9))),
            (vec![span(1, 9), span(2, 3)], Some(span(1, 9))),
            (vec![span(1, 3), span(3, 4)], Some(span(1, 4))),
            (vec![span(1, 3), span(4, 6)], Some(span(4, 6))),
            (vec![span(1, 3), span(4, 6), span(5, 8)], Some(span(4, 8))),
        ];
        for (spans, expected) in table {
            assert_eq!(last_span(spans.clone()), expected, "{spans:?}");
        }
    }
}
