#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// The rules of `deny.toml` for every library: its licence, where it comes from, known weaknesses, unwanted names.
import { spawnSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { join } from "node:path";
import { repository, runGuard } from "./lib/guard.mjs";
import { plantedWorkspace } from "./lib/workspace.mjs";

const RULES = "deny.toml";

function deny(root, ...options) {
  const limits = { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 };
  const run = spawnSync("cargo", ["deny", "--all-features", ...options], { cwd: root, ...limits });
  if (run.error) throw run.error;
  const output = `${run.stdout}${run.stderr}`.trim();
  return { refused: run.status !== 0, output };
}

function check(root) {
  if (root !== repository) return checkPlanted(root);
  const { refused, output } = deny(root, "check");
  return { problems: refused ? [output] : [], summary: `every library fits ${RULES}` };
}

/** A planted tree is judged by our own rules, without asking the network for known weaknesses. */
function checkPlanted(root) {
  copyFileSync(join(repository, RULES), join(root, RULES));
  const { refused, output } = deny(root, "--offline", "check", "licenses", "bans");
  return { problems: refused ? [output] : [], summary: "in order" };
}

const published = (name, licence) => {
  const files = plantedWorkspace({ "crates/core": { name } });
  const manifest = "crates/core/Cargo.toml";
  files[manifest] = files[manifest].replace("publish = false", `license = "${licence}"`);
  return files;
};
const planted = [
  { name: "a free licence", files: published("planted", "MIT") },
  { name: "a licence that does not fit", files: published("planted", "SSPL-1.0"), expect: /SSPL-1\.0/ },
  { name: "a second TLS stack", files: published("openssl", "MIT"), expect: /rustls is the one TLS stack/ },
];

await runGuard({ name: "dependencies", check, planted });
