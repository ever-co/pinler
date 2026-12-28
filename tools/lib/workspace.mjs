// SPDX-License-Identifier: Apache-2.0
// The crates of a Cargo workspace, as Cargo itself reads them.
import { execFileSync } from "node:child_process";
import { dirname, join, relative } from "node:path";

const slashes = (path) => path.replaceAll("\\", "/");

/** `[{ name, path, features, dependencies: [{ name, kind, own, optional, features }] }]`, with paths from the root. */
export function cratesOf(root) {
  const output = execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    stdio: ["ignore", "pipe", "pipe"],
  });
  const metadata = JSON.parse(output);
  return metadata.packages.map((found) => ({
    name: found.name,
    path: slashes(relative(metadata.workspace_root, dirname(found.manifest_path))),
    folder: dirname(found.manifest_path),
    features: found.features,
    dependencies: found.dependencies.map((dependency) => ({
      name: dependency.name,
      kind: dependency.kind ?? "normal",
      own: Boolean(dependency.path),
      optional: dependency.optional,
      features: dependency.features,
    })),
  }));
}

const section = (title, lines) => (lines.length > 0 ? `[${title}]\n${lines.join("\n")}\n` : "");

/**
 * A line of a planted manifest: another crate of the tree by its path, or a library by its name. Written as
 * `{ to, optional, features }` it can say more.
 */
function dependencyLine(entry, from, names) {
  const { to, optional = false, features = [] } = typeof entry === "string" ? { to: entry } : entry;
  if (!to.startsWith("crates/")) return `${to} = "1"`;
  const path = slashes(relative(join("/", from), join("/", to)));
  return `${names[to]} = { path = "${path}", optional = ${optional}, features = ${JSON.stringify(features)} }`;
}

const featureLines = (features = {}) =>
  Object.entries(features).map(([name, turnsOn]) => `${name} = ${JSON.stringify(turnsOn)}`);

/**
 * The files of a small workspace for a self-test:
 * `plantedWorkspace({ "crates/core": { name, uses: ["serde"], tests: [], features: {}, code: "..." } })`.
 */
export function plantedWorkspace(crates) {
  const names = Object.fromEntries(Object.entries(crates).map(([path, crate]) => [path, crate.name]));
  const files = {
    "Cargo.toml": `[workspace]\nresolver = "3"\nmembers = ${JSON.stringify(Object.keys(crates))}\n`,
  };
  for (const [path, crate] of Object.entries(crates)) {
    const lines = (entries = []) => entries.map((entry) => dependencyLine(entry, path, names));
    files[`${path}/Cargo.toml`] =
      `[package]\nname = "${crate.name}"\nversion = "0.1.0"\nedition = "2024"\npublish = false\n` +
      section("features", featureLines(crate.features)) +
      section("dependencies", lines(crate.uses)) +
      section("dev-dependencies", lines(crate.tests));
    files[`${path}/src/lib.rs`] = crate.code ?? "";
  }
  return files;
}
