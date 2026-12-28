// SPDX-License-Identifier: Apache-2.0
//! No mark that MDX would read as code is left in a body.

use super::body::Body;
use super::mdx_safe;
use crate::work::Work;

/// Places a text can stand in, around code of all kinds. The text stands where the at sign is.
const PLACES: [&str; 12] = [
    "@ and more\n@",
    "- one\n- @\n  @\n\n@",
    "> one\n> @\n@",
    "| a | b |\n|---|---|\n| @ | `@ | c` |\n@",
    "# @\n\n@\n===\n@",
    "One.[^1]\n\n[^1]: @\n    @",
    "[@](/a) and @",
    "See https://example.com/a@ and @",
    "- ```js\n  @\n  ```\n\n@\n\n```js\n@\n```\n@",
    "> ```\n> @\n\n@\n```\n@",
    "- one\n\n  ```\n@\n\n- @",
    "Run `a\n@` with @ and `c`.\n@",
];

#[test]
fn no_mark_is_left_that_mdx_would_read() {
    for place in PLACES {
        for text in [
            "{",
            "<",
            "{1 + 1}",
            "{ `a` }",
            "<b>",
            "</b>",
            "<Chart />",
            "\\{",
            "\\<",
            "\\\\{a}",
        ] {
            for line_end in ["\n", "\r\n", "\r"] {
                let markdown = place.replace('@', text).replace('\n', line_end);
                let safe = mdx_safe(&markdown).unwrap();
                assert!(
                    !Body::new(&safe).leaves_code(&Work::new()),
                    "{markdown:?} {safe:?}"
                );
            }
        }
    }
}
