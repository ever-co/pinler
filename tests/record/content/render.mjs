// SPDX-License-Identifier: Apache-2.0
// Article HTML and the article files, as the old functions write them: the examples of both Markdown specifications,
// 200 made-up long articles, and the edges of every rule around them (video addresses, the frame of a mini-tool, the
// nofollow rule, the place of the tool in the Markdown, the MDX escapes, names and paths, the kept date, git ids).
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { madeUpArticles } from './articles.mjs';
import { each, writeCases } from './cases.mjs';
import { covered, fileRules, renderRules, specFileRules, specRules } from './coverage.mjs';
import { edgeFiles } from './render-edges.mjs';
import { gitHubExtensionCases } from './extensions.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const htmlFrom = ['packages/providers/src/article-html.ts', 'apps/api/src/external-links.ts', 'packages/providers/src/contracts.ts'];
const fileFrom = ['apps/api/src/article-file.ts', 'packages/providers/src/article-html.ts'];

// The four forms every render case gives: players or bare addresses for videos, each without and with the mini-tool
// and the project's nofollow rule.
function renderer(providers, links) {
  return (markdown, tool, rule) => {
    const nofollow = links.nofollowRule(rule, rule.domain);
    return {
      player: providers.articleHtml(markdown),
      address: providers.articleHtml(markdown, { videos: 'address' }),
      playerTool: providers.articleHtml(markdown, { tool, nofollow }),
      addressTool: providers.articleHtml(markdown, { videos: 'address', tool, nofollow }),
    };
  };
}

// The four files every file case gives: `md` and `mdx`, each without and with the mini-tool, with the id git gives each.
function filer(files) {
  return (fields) => {
    const plain = { ...fields, tool: null };
    const written = {
      md: files.articleFile(plain, 'md'),
      mdx: files.articleFile(plain, 'mdx'),
      mdTool: files.articleFile(fields, 'md'),
      mdxTool: files.articleFile(fields, 'mdx'),
    };
    const ids = Object.fromEntries(Object.entries(written).map(([kind, text]) => [kind, files.gitBlobSha(text)]));
    return { ...written, ids, toolOffset: files.toolOffsetOf(fields.markdown.trim()) };
  };
}

async function markdownExamples() {
  const text = await readFile(join(here, 'markdown-examples.json'), 'utf8');
  return JSON.parse(text).examples;
}

const exampleRule = { domain: 'example.com', nofollowExternalLinks: true, followedDomains: ['example.net'] };
// A small tool, because the examples are many and the frame repeats it; the articles carry the larger ones.
const exampleTool = { title: 'T "1"', html: '<b>{1} & 2</b>\n', height: 200 };
const shortFields = { title: 'E', description: 'D', slug: 'e', language: 'en', date: '2026-12-08T10:00:00.000Z', updated: null, url: null,
  cover: null };

export async function renderFiles(tools) {
  const providers = await tools.old('packages/providers/dist/index.js');
  const links = await tools.old('apps/api/dist/external-links.js');
  const files = { ...(await tools.old('apps/api/dist/article-file.js')), toolOffsetOf: providers.toolOffset };
  const render = renderer(providers, links);
  const file = filer(files);
  const counts = {};
  const shown = {};
  const write = async (name, from, run, entries, refusal, rules) => {
    const cases = await writeCases(tools, name, from, run, entries, refusal);
    counts[name] = cases.length;
    if (rules) shown[name] = covered(name, cases, rules);
  };

  const examples = await markdownExamples();
  const ofPart = (part) => examples.filter((example) => example.part === part);
  const github = [...examples.filter((example) => example.part.startsWith('github-')), ...gitHubExtensionCases];
  const renderEntries = (list) => list.map(({ name, markdown }) => ({ name, input: [markdown, exampleTool, exampleRule] }));
  const fileEntries = (list) => list.map(({ name, markdown }) => ({ name, input: [{ ...shortFields, markdown, tool: exampleTool }] }));
  await write('html-markdown-spec', htmlFrom, render, renderEntries(ofPart('markdown')), undefined, specRules);
  await write('html-github-spec', htmlFrom, render, renderEntries(github));
  await write('file-markdown-spec', fileFrom, file, fileEntries(ofPart('markdown')), undefined, specFileRules);
  await write('file-github-spec', fileFrom, file, fileEntries(github));

  const articles = madeUpArticles(tools.seeded);
  const htmlEntries = articles.map(({ name, fields, rule }) => ({ name, input: [fields.markdown, fields.tool, rule] }));
  await write('html-articles', htmlFrom, render, htmlEntries, undefined, renderRules);
  await write('file-articles', fileFrom, file, articles.map(({ name, fields }) => ({ name, input: [fields] })), undefined, fileRules);

  await edgeFiles(tools, { providers, links, files, write, each });
  return { counts, shown };
}
