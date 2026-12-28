// SPDX-License-Identifier: Apache-2.0
//! A mail and its addresses in the form that leaves.

/// The line that ends a mail.
pub(crate) const END: &[u8] = b".\r\n";

/// The mail with every line ended and with a second dot where a line begins with one. None for a mail with a line break
/// that is not whole: servers read those in different ways, and one of them could end the mail there and take the rest
/// for commands of ours.
pub(crate) fn stuffed(mail: &[u8]) -> Option<Vec<u8>> {
    let mut written = Vec::with_capacity(mail.len() + 64);
    let mut before = b'\n';
    for (place, byte) in mail.iter().copied().enumerate() {
        let next = mail.get(place + 1).copied();
        let is_broken =
            (byte == b'\r' && next != Some(b'\n')) || (byte == b'\n' && before != b'\r');
        if is_broken || byte == 0 {
            return None;
        }
        if before == b'\n' && byte == b'.' {
            written.push(b'.');
        }
        written.push(byte);
        before = byte;
    }
    if !mail.is_empty() && before != b'\n' {
        written.extend_from_slice(b"\r\n");
    }
    Some(written)
}

/// Whether an address may stand between `<` and `>` in a command. Everything that could end it there is no part of one.
pub(crate) fn is_address(address: &str) -> bool {
    let is_part = |sign: char| sign.is_ascii_graphic() && !"<>".contains(sign);
    (3..=254).contains(&address.len()) && address.contains('@') && address.chars().all(is_part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(mail: &str) -> Option<String> {
        stuffed(mail.as_bytes()).map(|bytes| String::from_utf8(bytes).expect("text"))
    }

    #[test]
    fn a_line_that_begins_with_a_dot_has_two() {
        let mail = "A: b\r\n\r\n.\r\n..\r\nend.\r\n.last";
        let expected = "A: b\r\n\r\n..\r\n...\r\nend.\r\n..last\r\n";
        assert_eq!(written(mail).as_deref(), Some(expected));
        assert_eq!(written(".\r\n").as_deref(), Some("..\r\n"));
        assert_eq!(written("").as_deref(), Some(""));
    }

    /// The forms in which a mail was smuggled into another one.
    #[test]
    fn half_a_line_break_never_leaves() {
        for mail in [
            "a\nb",
            "a\n.\nb",
            "a\r.\rb",
            "a\r\n.\nb",
            "a\n.\r\nb",
            "a\r",
            "a\r\r\nb",
            "a\0b",
        ] {
            assert_eq!(written(mail), None, "{mail:?}");
        }
    }

    #[test]
    fn an_address_cannot_end_its_command() {
        assert!(is_address("ada+news@example.com"));
        for wrong in [
            "",
            "a@",
            "ada",
            "a@b> SIZE=1",
            "a@b\r\nRCPT TO:<c@d>",
            "a <a@b>",
            "ä@example.com",
        ] {
            assert!(!is_address(wrong), "{wrong:?}");
        }
    }
}
