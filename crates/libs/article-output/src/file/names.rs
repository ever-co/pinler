// SPDX-License-Identifier: Apache-2.0
//! Where the file of an article stands in a repository, and what a team may enter for it.

use ever_pinler_text_rules::characters::trim;

use super::FileExtension;

const OWNER_MAX_LENGTH: usize = 39;
const NAME_MAX_LENGTH: usize = 100;
const FOLDER_MAX_LENGTH: usize = 300;
const BRANCH_MAX_LENGTH: usize = 200;
const SYNC_ID_LENGTH: usize = 8;

/// Why an entry is refused, in the words the person reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FileRuleError {
    /// The repository is not named as owner and name.
    #[error("Enter the repository as owner/name, for example acme/website.")]
    Repository,
    /// The folder is too long.
    #[error("Keep the folder under {FOLDER_MAX_LENGTH} characters.")]
    FolderTooLong,
    /// The folder is not one inside the repository.
    #[error(
        "Use a folder inside the repository, for example content/blog, with letters, digits, dots, hyphens and \
         underscores."
    )]
    Folder,
    /// Git or GitHub would refuse the branch.
    #[error("Enter a valid branch name, for example main.")]
    Branch,
}

/// The repository as `owner/name`, in small letters: GitHub ignores the case of repository names, and one spelling keeps
/// a changed capital from reading as another repository.
///
/// # Errors
///
/// [`FileRuleError::Repository`] when the entry has another form.
pub fn checked_repository(entry: &str) -> Result<String, FileRuleError> {
    let repository = trim(entry);
    let (owner, name) = repository
        .split_once('/')
        .ok_or(FileRuleError::Repository)?;
    if !is_owner(owner) || !is_repository_name(name) {
        return Err(FileRuleError::Repository);
    }
    Ok(repository.to_ascii_lowercase())
}

fn is_owner(owner: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    let length = 1..=OWNER_MAX_LENGTH;
    length.contains(&owner.len()) && !owner.starts_with('-') && owner.bytes().all(allowed)
}

fn is_repository_name(name: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"._-".contains(&byte);
    let length = 1..=NAME_MAX_LENGTH;
    let dots_only = matches!(name, "." | "..");
    length.contains(&name.len()) && !dots_only && name.bytes().all(allowed)
}

/// A folder inside the repository, without slashes around it. Empty means the root of the repository.
///
/// # Errors
///
/// [`FileRuleError::FolderTooLong`] or [`FileRuleError::Folder`].
pub fn checked_folder(entry: &str) -> Result<String, FileRuleError> {
    let folder = trim(entry).trim_matches('/');
    if folder.is_empty() {
        return Ok(String::new());
    }
    if folder.encode_utf16().count() > FOLDER_MAX_LENGTH {
        return Err(FileRuleError::FolderTooLong);
    }
    if !folder.split('/').all(is_folder_name) {
        return Err(FileRuleError::Folder);
    }
    Ok(folder.to_owned())
}

fn is_folder_name(name: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"._@()+-".contains(&byte);
    let up = matches!(name, "." | "..");
    let of_git = name.eq_ignore_ascii_case(".git");
    !name.is_empty() && !up && !of_git && name.bytes().all(allowed)
}

/// The branch a site is built from. Every name that passes is one Git accepts.
///
/// # Errors
///
/// [`FileRuleError::Branch`] when the entry has another form.
pub fn checked_branch(entry: &str) -> Result<String, FileRuleError> {
    let branch = trim(entry);
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"._/-".contains(&byte);
    let length = 1..=BRANCH_MAX_LENGTH;
    let characters = length.contains(&branch.len()) && branch.bytes().all(allowed);
    let bad_start = branch.starts_with(['-', '/', '.']);
    let bad_end = branch.ends_with(['/', '.']) || branch.strip_suffix(".lock").is_some();
    let bad_parts = ["..", "//", "/."].iter().any(|part| branch.contains(part));
    if !characters || bad_start || bad_end || bad_parts {
        return Err(FileRuleError::Branch);
    }
    Ok(branch.to_owned())
}

/// The path of the file of an article in the repository.
#[must_use]
pub fn article_path(folder: &str, slug: &str, extension: FileExtension) -> String {
    let file = format!("{slug}.{}", extension.as_str());
    if folder.is_empty() {
        return file;
    }
    format!("{folder}/{file}")
}

/// The branch of a pull request. Each one gets its own, so a branch left behind by an earlier pull request is never
/// written over.
#[must_use]
pub fn sync_branch(slug: &str, sync_id: &str) -> String {
    let start: String = sync_id.chars().take(SYNC_ID_LENGTH).collect();
    format!("pinler/{slug}-{start}")
}
