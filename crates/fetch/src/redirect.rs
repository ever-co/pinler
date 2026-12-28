// SPDX-License-Identifier: Apache-2.0
//! An answer that leads to another address.

use ever_pinler_plugin_api::outbound::Method;

/// Whether the other side may have done what it was asked and shows the result elsewhere.
pub(crate) fn may_have_acted(method: Method, status: u16) -> bool {
    let reads = matches!(method, Method::Get | Method::Head);
    !reads && matches!(status, 301..=303)
}

#[cfg(test)]
mod tests {
    use super::{Method, may_have_acted};

    #[test]
    fn following_a_read_never_marks_a_write() {
        for method in [Method::Get, Method::Head] {
            for status in [301, 302, 303, 307, 308] {
                assert!(!may_have_acted(method, status));
            }
        }
    }

    #[test]
    fn a_write_can_already_have_taken_effect_before_the_result_is_read() {
        for method in [Method::Post, Method::Put, Method::Patch, Method::Delete] {
            for status in 301..=303 {
                assert!(may_have_acted(method, status));
            }
        }
    }

    #[test]
    fn a_redirect_that_repeats_the_write_does_not_confirm_it() {
        for status in [307, 308] {
            assert!(!may_have_acted(Method::Post, status));
        }
    }

    #[test]
    fn other_redirection_statuses_do_not_mark_a_write() {
        for status in [300, 304, 305, 306] {
            assert!(!may_have_acted(Method::Put, status));
        }
    }
}
