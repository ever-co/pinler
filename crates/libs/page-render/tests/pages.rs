// SPDX-License-Identifier: Apache-2.0
//! Eight forms in three languages give the bytes that somebody read. When a page changes, its new form is written to the
//! folder of the test run, to be read and copied beside this file.
#![allow(clippy::expect_used, reason = "a test stops where it fails")]

mod common;

use std::fs;
use std::path::Path;

use common::{LANGUAGES, draw, forms};

/// The rules every page shares stand in a file of their own already, and one tag in each line shows what changed.
fn for_reading(page: &str) -> String {
    let base = include_str!("../src/base.css").replace("\r\n", "\n");
    let (licence, base) = base.split_once('\n').expect("a first line");
    assert!(licence.starts_with("/* SPDX") && !page.contains(licence));
    assert!(page.contains(base), "the page has the rules of every page");
    let short = page.replace(base, "/* base.css */");
    short.replace("><", ">\n<")
}

#[test]
fn every_page_is_the_one_somebody_read() {
    let forms = forms();
    assert_eq!(forms.forms.len(), 8);
    let pictures = forms.pictures();
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages");
    let written = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pages");
    fs::create_dir_all(&written).expect("a folder");
    let mut changed = Vec::new();
    for form in &forms.forms {
        for (tag, ..) in LANGUAGES {
            let page = for_reading(&draw(form, &pictures, tag));
            let name = format!("{}.{tag}.html", form.name);
            let known = fs::read_to_string(here.join(&name)).unwrap_or_default();
            if known.replace("\r\n", "\n") != page {
                fs::write(written.join(&name), &page).expect("the page is written");
                changed.push(name);
            }
        }
    }
    assert_eq!(
        changed,
        [] as [String; 0],
        "read these in {}",
        written.display()
    );
}

#[test]
fn the_same_values_give_the_same_bytes() {
    let forms = forms();
    let pictures = forms.pictures();
    for form in &forms.forms {
        assert_eq!(
            draw(form, &pictures, "ar"),
            draw(form, &pictures, "ar"),
            "{}",
            form.name
        );
    }
}
