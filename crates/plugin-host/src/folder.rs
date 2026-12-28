// SPDX-License-Identifier: Apache-2.0
//! The one folder an operator named for a plugin.

use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::{IdGenerator, SystemIds};
use ever_pinler_plugin_api::host::{Folder, OTHER_BYTES, WriteMode};

/// The ending of a file while [`WriteMode::Replace`] writes it.
const WRITING: &str = ".part";

/// A folder on the disk of the server.
#[derive(Debug)]
pub(crate) struct DiskFolder(pub(crate) PathBuf);

#[async_trait]
impl Folder for DiskFolder {
    async fn write(&self, file_name: &str, bytes: &[u8], mode: WriteMode) -> Answer<()> {
        let path = self.0.join(plain_name(file_name)?);
        let bytes = bytes.to_vec();
        on_disk("not_written", file_name, move || write(&path, &bytes, mode)).await
    }

    async fn read(&self, file_name: &str) -> Answer<Option<Vec<u8>>> {
        let path = self.0.join(plain_name(file_name)?);
        on_disk("not_read", file_name, move || {
            unless_missing(std::fs::read(path))
        })
        .await
    }

    async fn remove(&self, file_name: &str) -> Answer<bool> {
        let path = self.0.join(plain_name(file_name)?);
        let removed = move || unless_missing(std::fs::remove_file(path)).map(|done| done.is_some());
        on_disk("not_removed", file_name, removed).await
    }

    async fn keep(&self, below: &str, file_name: &str, bytes: &[u8]) -> Answer<()> {
        let folder = self.0.join(plain_name(below)?);
        let name = plain_name(file_name)?.to_owned();
        let bytes = bytes.to_vec();
        let kept = on_disk("not_written", file_name, move || {
            keep(&folder, &name, &bytes)
        });
        if kept.await? {
            return Ok(());
        }
        let log = format!("{file_name} is there already with other bytes");
        Err(CallError::permanent(OTHER_BYTES, log))
    }

    async fn names(&self) -> Answer<Vec<String>> {
        let folder = self.0.clone();
        on_disk("not_listed", "the folder", move || names(&folder)).await
    }
}

/// Runs a call to the disk beside the tasks that answer requests.
async fn on_disk<T: Send + 'static>(
    code: &'static str,
    file_name: &str,
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Answer<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(std::io::Error::other)
        .flatten()
        .map_err(|error| CallError::retry(code, format!("{file_name}: {error}")))
}

/// A file or a folder that is not there is no error.
fn unless_missing<T>(result: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The files of the folder, without the ones being written. A name that is no text is left out too.
fn names(folder: &Path) -> std::io::Result<Vec<String>> {
    let Some(entries) = unless_missing(std::fs::read_dir(folder))? else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let is_file = entry.file_type()?.is_file();
        let name = entry.file_name().into_string();
        let name = name.ok().filter(|name| is_file && !name.ends_with(WRITING));
        names.extend(name);
    }
    Ok(names)
}

/// The name, when it stays inside the folder.
fn plain_name(name: &str) -> Answer<&Path> {
    let path = Path::new(name);
    let mut parts = path.components();
    let is_one_name = matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none();
    let has_separator = name.contains(['/', '\\', ':']);
    if is_one_name && !has_separator {
        return Ok(path);
    }
    let log = format!("{name} is no plain file name");
    Err(CallError::permanent("bad_file_name", log))
}

fn write(path: &Path, bytes: &[u8], mode: WriteMode) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    match mode {
        WriteMode::CreateNew => options
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(bytes),
        WriteMode::Append => options
            .append(true)
            .create(true)
            .open(path)?
            .write_all(bytes),
        WriteMode::Replace => {
            let mut beside = OsString::from(path);
            beside.push(WRITING);
            std::fs::write(&beside, bytes)?;
            std::fs::rename(&beside, path)
        }
    }
}

/// Keeps a file that is there whole or not at all: it is written under a hidden name, flushed, and then linked to its own.
/// A link never replaces a file, so two servers that keep the same one leave one. Says whether the file now holds these
/// bytes.
fn keep(folder: &Path, name: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    make_private_folder(folder)?;
    let mut hidden = OsString::from(".");
    hidden.push(name);
    hidden.push(format!("-{}.tmp", SystemIds.next()));
    let hidden = folder.join(hidden);
    let kept =
        write_private(&hidden, bytes).and_then(|()| link(&hidden, &folder.join(name), bytes));
    let removed = unless_missing(std::fs::remove_file(&hidden));
    let kept = kept?;
    removed.map(|_| kept)
}

fn link(hidden: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    match std::fs::hard_link(hidden, target) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Ok(std::fs::read(target)? == bytes)
        }
        Err(error) => Err(error),
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Only the account of the server may open a folder it makes. On Windows the folder keeps the rules of the one above it.
fn make_private_folder(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    #[test]
    fn a_name_never_leaves_the_folder() {
        assert!(plain_name("alerts.jsonl").is_ok());
        for outside in ["", ".", "..", "../a", "a/b", "a\\b", "/a", "c:a"] {
            assert!(plain_name(outside).is_err(), "{outside}");
        }
    }

    #[tokio::test]
    async fn the_three_ways_to_write() {
        let path = std::env::temp_dir().join(format!("pinler-folder-{}", std::process::id()));
        std::fs::create_dir_all(&path).expect("a folder");
        let folder = DiskFolder(path.clone());
        let read = || std::fs::read_to_string(path.join("a.txt")).expect("a file");

        let first = folder.write("a.txt", b"one", WriteMode::CreateNew).await;
        assert_eq!(first, Ok(()));
        let again = folder.write("a.txt", b"two", WriteMode::CreateNew).await;
        assert_eq!(again.expect_err("it is there").code, "not_written");
        assert_eq!(read(), "one");
        let added = folder.write("a.txt", b", two", WriteMode::Append).await;
        assert_eq!(added, Ok(()));
        assert_eq!(read(), "one, two");
        let replaced = folder.write("a.txt", b"three", WriteMode::Replace).await;
        assert_eq!(replaced, Ok(()));
        assert_eq!(read(), "three");
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }

    /// A folder of the test, not made yet.
    fn folder_of(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pinler-folder-{test}-{}", std::process::id()))
    }

    fn entries(folder: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(folder).expect("a folder");
        let name = |entry: std::io::Result<std::fs::DirEntry>| {
            let name = entry.expect("an entry").file_name();
            name.into_string().expect("text")
        };
        entries.map(name).collect()
    }

    #[tokio::test]
    async fn a_kept_file_is_whole_and_never_replaced() {
        let path = folder_of("keep");
        let folder = DiskFolder(path.clone());
        for _ in 0..2 {
            assert_eq!(folder.keep("acme", "one.json", b"one").await, Ok(()));
        }
        let other = folder.keep("acme", "one.json", b"two").await;
        let other = other.expect_err("the first one stays");
        assert_eq!(
            (other.kind, &*other.code),
            (Failure::Permanent, OTHER_BYTES)
        );
        let inner = path.join("acme");
        let kept = std::fs::read(inner.join("one.json")).expect("the file");
        assert_eq!(kept, b"one");
        assert_eq!(entries(&inner), ["one.json"], "no hidden file is left");
        for (below, name) in [("..", "a"), ("a/b", "a"), ("acme", "../a"), ("", "a")] {
            let outside = folder.keep(below, name, b"one").await;
            assert_eq!(outside.expect_err("outside").code, "bad_file_name");
        }
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }

    #[tokio::test]
    async fn servers_that_keep_one_file_at_once_leave_one() {
        let path = folder_of("keep-at-once");
        let folder = DiskFolder(path.clone());
        let once = || folder.keep("acme", "one.json", b"the same bytes");
        let answers = tokio::join!(once(), once(), once(), once());
        assert_eq!(answers, (Ok(()), Ok(()), Ok(()), Ok(())));
        assert_eq!(entries(&path.join("acme")), ["one.json"]);
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_kept_leaves_nothing_behind() {
        let path = folder_of("keep-fails");
        let folder = DiskFolder(path.clone());
        std::fs::create_dir_all(path.join("acme").join("one.json")).expect("a folder in its place");
        let failed = folder.keep("acme", "one.json", b"one").await;
        assert_eq!(failed.expect_err("no file").kind, Failure::Retry);
        assert_eq!(entries(&path.join("acme")), ["one.json"], "no hidden file");
        std::fs::write(path.join("a-file"), b"no folder").expect("a file");
        let failed = folder.keep("a-file", "one.json", b"one").await;
        assert_eq!(failed.expect_err("no folder").kind, Failure::Retry);
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_server_may_read_a_kept_file() {
        use std::os::unix::fs::PermissionsExt;

        let path = folder_of("keep-private");
        let folder = DiskFolder(path.clone());
        assert_eq!(folder.keep("acme", "one.json", b"one").await, Ok(()));
        let mode = |path: &Path| {
            let about = std::fs::metadata(path).expect("it is there");
            about.permissions().mode() & 0o777
        };
        let inner = path.join("acme");
        assert_eq!(mode(&inner), 0o700);
        assert_eq!(mode(&inner.join("one.json")), 0o600);
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }

    #[tokio::test]
    async fn files_are_read_listed_and_removed() {
        let path = std::env::temp_dir().join(format!("pinler-folder-read-{}", std::process::id()));
        let folder = DiskFolder(path.clone());
        assert_eq!(
            folder.names().await,
            Ok(Vec::new()),
            "a folder not made yet holds nothing"
        );
        assert_eq!(folder.read("a.txt").await, Ok(None));
        std::fs::create_dir_all(&path).expect("a folder");
        let written = folder.write("a.txt", b"one", WriteMode::Replace).await;
        assert_eq!(written, Ok(()));
        std::fs::write(path.join("b.txt.part"), b"half").expect("a file being written");
        std::fs::create_dir(path.join("inner")).expect("a folder inside");
        assert_eq!(folder.names().await, Ok(vec!["a.txt".to_owned()]));
        assert_eq!(folder.read("a.txt").await, Ok(Some(b"one".to_vec())));
        assert_eq!(folder.remove("a.txt").await, Ok(true));
        assert_eq!(folder.remove("a.txt").await, Ok(false));
        assert_eq!(folder.read("a.txt").await, Ok(None));
        let outside = folder.read("../a.txt").await;
        assert_eq!(outside.expect_err("outside").code, "bad_file_name");
        std::fs::remove_dir_all(&path).expect("the folder is gone");
    }
}
