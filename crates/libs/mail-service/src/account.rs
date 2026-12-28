// SPDX-License-Identifier: Apache-2.0
//! The values of an account.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_plugin_api::host::HostHandle;

/// A value of the account without the spaces around it. None for one that is empty.
#[must_use]
pub fn filled<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then_some(value)
}

/// The key of the account, which travels in a header. One that cannot stand there, for example because a line break was
/// copied into it, is refused like a wrong one before anything leaves.
pub fn key<'a>(host: &'a HostHandle, service: &str, field: &str) -> Answer<&'a str> {
    let fits = |key: &&str| key.bytes().all(|byte| byte.is_ascii_graphic());
    let refused = || {
        let sentence = format!("The key for {service} is not complete. Copy it again and save it.");
        failed(codes::LOGIN_REFUSED, format!("{service}: no usable key")).person(sentence)
    };
    filled(host, field).filter(fits).ok_or_else(refused)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ever_pinler_core::contract::Failure;
    use ever_pinler_core::name::PluginId;
    use ever_pinler_test_utils::test_clock;

    use super::*;

    fn account(value: &str) -> HostHandle {
        let id = PluginId::from_static("ever.mail-sender.made-up");
        let builder = HostHandle::builder(id, Arc::new(test_clock()));
        builder.credentials([("key", value)]).build()
    }

    #[test]
    fn a_key_with_a_line_break_in_it_never_leaves() {
        assert_eq!(key(&account(" made-up \n"), "Acme", "key"), Ok("made-up"));
        for wrong in ["", "  ", "made\r\nBcc: x", "schlüssel"] {
            let refused = key(&account(wrong), "Acme", "key").expect_err("refused");
            assert_eq!(
                (&*refused.code, refused.kind),
                ("login_refused", Failure::Halt)
            );
            assert_eq!(refused.log, "Acme: no usable key");
        }
        assert!(key(&account("made-up"), "Acme", "other").is_err());
    }
}
