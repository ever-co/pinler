// SPDX-License-Identifier: Apache-2.0
// Where a branch left `develop`, in any checkout: a full clone, a check's checkout that holds only the checked commit
// and its first parent, or a single commit.
import { execFileSync } from "node:child_process";

function git(root, ...options) {
  return execFileSync("git", options, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
}

function commitOf(root, name) {
  try {
    return git(root, "rev-parse", "--verify", "--quiet", `${name}^{commit}`);
  } catch {
    return null;
  }
}

/**
 * The commit where HEAD left `develop`: the merge base with `origin/develop`. A checkout made for a check holds no
 * other branch, but there the first parent of the checked commit is the branch it goes into. Null when the checkout
 * holds neither, or not enough history to find the base.
 */
export function developBase(root) {
  const develop = commitOf(root, "origin/develop") ?? commitOf(root, "HEAD^1");
  if (!develop) return null;
  try {
    return git(root, "merge-base", "HEAD", develop);
  } catch {
    return null;
  }
}

/** The text of `path` at `commit`, or null when the file was not there. */
export function fileAt(root, commit, path) {
  if (git(root, "ls-tree", "--name-only", commit, path) === "") return null;
  return git(root, "show", `${commit}:${path}`);
}
