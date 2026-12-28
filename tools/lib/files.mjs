// SPDX-License-Identifier: Apache-2.0
// The files a guard looks at: what Git knows, plus new files that are not ignored.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";

function listed(root) {
  const output = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return output.split("\n").filter((path) => path && existsSync(join(root, path)));
}

function walked(root) {
  return readdirSync(root, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name).slice(root.length + 1).replaceAll("\\", "/"));
}

/** Paths from the root, with forward slashes. A planted tree has no repository and is read from the disk. */
export function filesOf(root) {
  return existsSync(join(root, ".git")) ? listed(root) : walked(root);
}
