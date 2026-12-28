#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Two words of the app have one meaning each.
//
//   node tools/check-words.mjs [folder]
//   node tools/check-words.mjs --self-test
//
// A "campaign" is a message to a group of people, so the word stands only in the texts of that feature. An "agent" is a
// program that works for a person, never a person. This guard reads the catalogues (the files under `texts/`) and the
// `labels` of the features. A text that says one of the words in its right meaning has its line below, with the reason
// where the word alone does not give it. A line that no text needs any more is refused too, so the lists stay short.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";
import { readSource } from "./lib/web-source.mjs";

const SOURCES = /^packages\/(?:shell|(?:features|kit|runtime)\/[^/]+)\/src\/.*\.tsx?$/;
const TESTS = /\.test\.tsx?$/;
const CATALOGUE = /\/texts\/[a-z-]+\.ts$/;
const LABELS = /\blabels[:=]\{en:\{[^{}]*$/;
const CAMPAIGNS = /^packages\/features\/campaigns\//;
const PLACE = /\{\w+\}/g;

const CAMPAIGN = /\bcampaigns?\b/i;
const AGENT = /\bagents?\b/i;

/** Texts outside the campaign feature that say "campaign", by file. */
const OLD_TITLE = "a page keeps the title it had in the old app";
const SAY_CAMPAIGN = {
  "packages/features/audits/src/index.ts": [["Campaign trend", OLD_TITLE]],
  "packages/features/audits/src/texts/en.ts": [["Campaign trend", OLD_TITLE]],
  "packages/shell/src/texts/areas.ts": [["Campaigns", "the menu names the area of the campaigns"]],
};

/** Texts that say "agent" and mean a program, by file. `…` stands for the rest of a long text. */
const MEAN_A_PROGRAM = {
  "packages/features/alerts/src/texts/en.ts": ["Raised when an agent records a reply…", "Raised when an agent or Pinler writes a draft…"],
  "packages/features/audits/src/texts/en.ts": ["Task for an agent", "Give this to an agent that can change the site…"],
  "packages/features/content/src/texts/en.ts": ["your agent", "…let your agent or Pinler write it…", "…ask your agent to write it…"],
  "packages/features/mentions/src/texts/en.ts": ["your agent", "My agent sent it"],
  "packages/features/site-data/src/texts/en.ts": ["Asked by people and agents today", "…kept for people and agents until…", "An agent"],
  "packages/features/submissions/src/texts/en.ts": [
    "AI agent",
    "Agent route",
    "…ask your coding agent to fill it in…",
    "Ask your coding agent to publish…",
    "Ask your coding agent to send…",
    "Your agent",
  ],
  "packages/features/toolbox/src/texts/en.ts": ["…the command line or an agent…"],
  "packages/shell/src/texts/en.ts": ["AI agents that run your business", "Engineers and operated agents for hire"],
};

const spaced = (text) => text.replace(PLACE, "").replace(/\s+/g, " ").trim();

/** What a file gives a person to read: a catalogue whole, any other file its labels. */
function textsOf(path, raw) {
  const { strings } = readSource(raw, path.endsWith(".tsx"));
  const isName = ({ value, at }) => raw.slice(at + value.length + 2).trimStart().startsWith(":");
  const isRead = (string) => !isName(string) && (CATALOGUE.test(path) || LABELS.test(string.before));
  return strings.filter(isRead).map(({ value }) => spaced(value));
}

function stands(line, text) {
  if (!line.includes("…")) return text === line;
  return text.includes(line.replaceAll("…", ""));
}

/** The texts that say a word without a line, and the lines without a text. */
function problemsOf({ path, texts, word, lines, advice }) {
  const saying = texts.filter((text) => word.test(text));
  const unlisted = saying.filter((text) => !lines.some((line) => stands(line, text)));
  const unused = lines.filter((line) => !saying.some((text) => stands(line, text)));
  return [
    ...unlisted.map((text) => `${path}: "${text}" ${advice}`),
    ...unused.map((line) => `${path}: no text says "${line}" any more; take its line out of tools/check-words.mjs`),
  ];
}

function check(root) {
  const files = filesOf(root).filter((path) => SOURCES.test(path) && !TESTS.test(path));
  const problems = files.flatMap((path) => {
    const texts = textsOf(path, readFileSync(join(root, path), "utf8"));
    const campaigns = {
      path,
      texts,
      word: CAMPAIGN,
      lines: (SAY_CAMPAIGN[path] ?? []).map(([line]) => line),
      advice: "says campaign, and a campaign is a message to a group of people; use the name of what it is",
    };
    const agents = {
      path,
      texts,
      word: AGENT,
      lines: MEAN_A_PROGRAM[path] ?? [],
      advice: "says agent; a program gets its line in tools/check-words.mjs, a person another word",
    };
    return [...(CAMPAIGNS.test(path) ? [] : problemsOf(campaigns)), ...problemsOf(agents)];
  });
  return { problems, summary: `campaign and agent keep their meaning in the texts of ${files.length} files` };
}

const catalogue = (feature, body) => ({ [`packages/features/${feature}/src/texts/en.ts`]: `export default {\n${body}\n} as const;\n` });
const planted = [
  { name: "the texts of the campaigns", files: catalogue("campaigns", "  title: 'Campaigns',\n  send: 'Send the campaign',") },
  {
    name: "a name, a place and a comment are no words a person reads",
    files: catalogue("pins", "  campaign: 'Plan of {campaign}',\n  // An agent.\n  'sender.agent': 'Sent',"),
  },
  {
    name: "a plan that is called a campaign",
    files: catalogue("pins", "  title: 'Plan a campaign',"),
    expect: /pins\/src\/texts\/en\.ts: "Plan a campaign" says campaign/,
  },
  {
    name: "a campaign in one of the forms of a number",
    files: catalogue("pins", "  sent: { one: '{count} pin', other: '{count} campaigns' },"),
    expect: /"campaigns" says campaign/,
  },
  {
    name: "a page of another feature with campaign in its title",
    files: { "packages/features/pins/src/index.ts": "export default defineFeature({\n  labels: { en: { pins: 'Pin campaigns' } },\n});\n" },
    expect: /pins\/src\/index\.ts: "Pin campaigns" says campaign/,
  },
  {
    name: "a person who is called an agent",
    files: catalogue("pins", "  seller: 'The agent of this account',"),
    expect: /pins\/src\/texts\/en\.ts: "The agent of this account" says agent/,
  },
  {
    name: "a listed text that is gone",
    files: catalogue("toolbox", "  runsNote: 'Every run of the workspace.',"),
    expect: /toolbox\/src\/texts\/en\.ts: no text says "…the command line or an agent…" any more/,
  },
];

await runGuard({ name: "words", check, planted });
