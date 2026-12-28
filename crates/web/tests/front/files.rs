// SPDX-License-Identifier: Apache-2.0
//! The files of the app, and its entry page at every address that is none.

use axum::Router;
use axum::http::StatusCode;
use ever_pinler_web::AppFiles;

use crate::support::{ask, door, folder, get, request, write};

fn app(name: &str) -> Router {
    let folder = folder(name);
    write(&folder, "favicon.svg", "<svg/>");
    write(&folder, "assets/app-1a2b.js", "start()");
    door(&folder).into_router()
}

#[tokio::test]
async fn an_address_of_the_app_is_the_entry_page() {
    let app = app("entry");
    for path in ["/", "/reports", "/projects/1/runs?page=2", "/apiary"] {
        let answer = get(&app, path).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(answer.header("cache-control"), "no-store");
        assert!(answer.text.ends_with("</head><p>the app</p>"), "{path}");
    }
}

#[tokio::test]
async fn the_entry_page_by_its_name_is_the_entry_page() {
    let folder = folder("entry-by-name");
    let mut door = door(&folder);
    let entry = "<head><script nonce=\"pinler-nonce\"></script></head><p>the app</p>";
    write(&folder, "index.html", entry);
    door.files = Some(AppFiles::open(&folder).expect("an app"));
    let app = door.into_router();
    let named = get(&app, "/index.html").await;
    assert_eq!(named.status, StatusCode::OK);
    assert_eq!(named.header("cache-control"), "no-store");
    let policy = named.header("content-security-policy");
    assert!(policy.contains("'nonce-"), "{policy}");
    assert!(!named.text.contains("pinler-nonce"), "{}", named.text);
    assert!(
        named.text.contains("\"session\":\"none\""),
        "{}",
        named.text
    );
    let answer = ask(&app, request("POST", "/index.html")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn every_spelling_that_opens_the_entry_file_is_the_entry_page() {
    let folder = folder("entry-by-spelling");
    let mut door = door(&folder);
    let entry = "<head><script nonce=\"pinler-nonce\"></script></head><p>the app</p>";
    write(&folder, "index.html", entry);
    door.files = Some(AppFiles::open(&folder).expect("an app"));
    let app = door.into_router();
    for spelling in [
        "/%69ndex.html",
        "//index.html",
        "/./index.html",
        "/.//%2E/index.html",
    ] {
        let named = get(&app, spelling).await;
        assert_eq!(named.status, StatusCode::OK, "{spelling}");
        assert_eq!(named.header("cache-control"), "no-store", "{spelling}");
        assert!(
            !named.text.contains("pinler-nonce"),
            "{spelling}: {}",
            named.text
        );
        assert!(named.text.contains("\"session\":\"none\""), "{spelling}");
    }
    // Whether these open the file depends on the file system; either way the file alone never comes back.
    for spelling in ["/INDEX.HTML", "/index.html.", "/Index.html%20"] {
        let named = get(&app, spelling).await;
        assert!(
            !named.text.contains("pinler-nonce"),
            "{spelling}: {}",
            named.text
        );
    }
}

/// NTFS also opens a file by the name of its data stream, and by its short name where the volume makes them. Another
/// system opens no file by those names, so there they are a missing file. The file itself is never sent.
#[tokio::test]
async fn a_name_only_windows_gives_the_entry_file_is_the_entry_page_there() {
    let folder = folder("entry-by-windows-name");
    let mut door = door(&folder);
    let entry = "<head><script nonce=\"pinler-nonce\"></script></head><p>the app</p>";
    write(&folder, "index.html", entry);
    door.files = Some(AppFiles::open(&folder).expect("an app"));
    let app = door.into_router();
    let mut spellings = vec!["/index.html::$DATA", "/index.html%3A%3A%24DATA"];
    if folder.join("INDEX~1.HTM").is_file() {
        spellings.push("/INDEX~1.HTM");
    }
    for spelling in spellings {
        let named = get(&app, spelling).await;
        assert!(
            !named.text.contains("pinler-nonce"),
            "{spelling}: {}",
            named.text
        );
        if cfg!(windows) {
            assert_eq!(named.status, StatusCode::OK, "{spelling}: {}", named.text);
            assert!(named.text.contains("\"session\":\"none\""), "{spelling}");
        } else {
            let missing = StatusCode::NOT_FOUND;
            assert_eq!(named.status, missing, "{spelling}: {}", named.text);
        }
    }
}

#[tokio::test]
async fn a_file_is_itself_and_one_named_by_its_content_is_kept() {
    let app = app("files");
    let answer = get(&app, "/favicon.svg").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header("cache-control"), "no-cache");
    assert_eq!(answer.text, "<svg/>");
    let answer = get(&app, "/assets/app-1a2b.js").await;
    let kept = "public, max-age=31536000, immutable";
    assert_eq!(answer.header("cache-control"), kept);
    assert_eq!(answer.text, "start()");
}

#[tokio::test]
async fn a_missing_file_is_missing() {
    let app = app("missing");
    for path in ["/assets/app-0000.js", "/robots.txt", "/../Cargo.toml"] {
        let answer = get(&app, path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(answer.header("cache-control"), "no-cache");
    }
    let answer = ask(&app, request("POST", "/reports")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn no_way_of_writing_a_path_leaves_the_folder() {
    let app = app("traversal");
    let beside = folder("traversal").join("../traversal-secret.txt");
    std::fs::write(beside, "made-up secret").expect("a file");
    for path in [
        "/../traversal-secret.txt",
        "/%2e%2e/traversal-secret.txt",
        "/%2E%2E/traversal-secret.txt",
        "/assets/%2e%2e/%2e%2e/traversal-secret.txt",
        "/..%2ftraversal-secret.txt",
        "/..%5ctraversal-secret.txt",
        "/assets/..%5c..%5ctraversal-secret.txt",
        "/..\\traversal-secret.txt",
        "/assets\\..\\..\\traversal-secret.txt",
    ] {
        let answer = get(&app, path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!answer.text.contains("secret"), "{path}: {}", answer.text);
    }
}

#[tokio::test]
async fn a_folder_without_an_entry_page_is_no_app() {
    let refused = AppFiles::open(&folder("empty")).expect_err("it is empty");
    assert!(refused.to_string().ends_with("has no index.html"));
    let mut door = door(&folder("unused"));
    door.files = None;
    let app = door.into_router();
    assert_eq!(get(&app, "/").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/api/boot").await.status, StatusCode::OK);
}
