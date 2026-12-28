// SPDX-License-Identifier: Apache-2.0
//! Files: read as a person names them, written so that a stopped program leaves either the old one or the new one.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::Path;

use super::failure::{Failure, Outcome};

/// Who may read a file this program writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Readers {
    /// Only the person.
    Owner,
    /// Whoever the folder allows; an existing file keeps its own rule.
    Usual,
}

/// The text of a file a person named. A dash is the standard input.
pub(crate) fn text_of(name: &str) -> Outcome<String> {
    let read = if name == "-" {
        let mut text = String::new();
        io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        fs::read_to_string(name)
    };
    read.map_err(|error| Failure::usage(format!("`{name}` cannot be read: {error}")))
}

/// Writes the whole file, with its folder when that is missing.
pub(crate) fn write(path: &Path, text: &str, readers: Readers) -> io::Result<()> {
    // A settings file that is a link to another place keeps being one.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    let beside = target.with_file_name(name);
    let written = fill(&beside, &target, text, readers).and_then(|()| fs::rename(&beside, &target));
    if written.is_err() {
        // The write already failed; what is left of it is only tidied up.
        let _ = fs::remove_file(&beside);
    }
    written
}

fn fill(beside: &Path, target: &Path, text: &str, readers: Readers) -> io::Result<()> {
    let mut file = create(beside, readers)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    if readers == Readers::Usual
        && let Ok(known) = fs::metadata(target)
    {
        fs::set_permissions(beside, known.permissions())?;
    }
    Ok(())
}

#[cfg(unix)]
fn create(path: &Path, readers: Readers) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if readers == Readers::Owner {
        options.mode(0o600);
    }
    options.open(path)
}

/// On Windows the folder of the settings belongs to the person, and a file takes the rule of its folder.
#[cfg(not(unix))]
fn create(path: &Path, _readers: Readers) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_with_its_folder_and_replaced_whole() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("deep").join("settings.json");
        write(&path, "a first long text", Readers::Owner).expect("written");
        write(&path, "second", Readers::Owner).expect("replaced");
        assert_eq!(fs::read_to_string(&path).expect("readable"), "second");
        let left = fs::read_dir(path.parent().expect("a folder")).expect("listed");
        assert_eq!(left.count(), 1, "nothing else is left behind");
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_for_its_owner_only() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("keys.json");
        write(&path, "{}", Readers::Owner).expect("written");
        let mode = fs::metadata(&path).expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
