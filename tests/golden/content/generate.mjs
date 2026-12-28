// SPDX-License-Identifier: Apache-2.0
// What the old content module writes (spec 031): article HTML, article files and the rules around them. The parts live
// in tests/record/content, because this folder holds only what they write.
//
//   node tests/golden/generate.mjs content            writes the files
//   node tests/golden/generate.mjs --check content    fails when one differs
import { renderFiles } from '../../record/content/render.mjs';
import { oldUnitTestFiles, oldUnitTests } from '../../record/content/old-unit-tests.mjs';

// Written here by hand, next to what the generator counts.
const changedSince = [
  '## Where Pinler writes something else today',
  '',
  'MDX read a `{` or `<` of these articles as code, or could not compile the file. The cases keep what the old code wrote;',
  '`crates/libs/article-output/src/tests/files.rs` names them and holds what is written today.',
  '',
  '- `mdx-safe.json`: the nine cases with a mark that has its backslash already. The old code wrote a second one, which',
  '  takes the meaning of the first away.',
  '- `file-markdown-spec.json`: `mdx` and `mdxTool` of `spec_test_12` and `spec_test_14`, for the same reason.',
  '- `file-github-spec.json`: `mdx` and `mdxTool` of `autolink cut at less-than`. The address took the backslash in.',
  '',
  'Two more forms have no case here: text behind a code block that opens right behind the marker of a list, and text beside',
  'code between backticks that goes over two lines. For the first one, the article',
  '',
  '    - ```js',
  '      a({ b });',
  '      ```',
  '',
  '    A chair costs {price}.',
  '',
  'ended in `A chair costs {price}.` in the file before, and ends in `A chair costs \\{price\\}.` today. A file changes only',
  'when its text holds such a mark; the tests of `apps/api/test/article-file.test.mjs` compile them all.',
];

function readme(counts, shown) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  const shows = Object.entries(shown).flatMap(([name, rules]) => Object.entries(rules).map(([rule, count]) => '| `' + name + '.json` | ' + rule + ' | ' + count + ' |'));
  return ['# What the old content module writes', '',
    'Written by `generate.mjs` from the branch `old` (checkout passed via `--old`, commit `1fb25dd2`, built with',
    '`pnpm build`), never by hand, with Node 26.15: `node tests/golden/generate.mjs content`, and `--check` to compare.',
    'Every file names the old files it comes from in `from`.', '',
    'A file holds `cases` in the form `crates/libs/golden-cases` reads: `input` is the list of values the old function',
    'got, `output` what it answered, or `error` the sentence it refused with. `name` says which case it is.', '',
    '- `html-*`: input `[markdown, tool, rule]`. The output holds four forms of the article HTML: `player` and `address`',
    '  (videos as players or as bare addresses, no tool, no nofollow), `playerTool` and `addressTool` (the same with the',
    '  mini-tool and the nofollow rule of `rule`, which is `nofollowRule(rule, rule.domain)` of `external-links.ts`).',
    '- `file-*`: input `[fields]`, the fields of `articleFile`. The output holds `md` and `mdx` without the tool, `mdTool`',
    '  and `mdxTool` with `fields.tool`, the git id of each in `ids`, and `toolOffset` of the trimmed Markdown.',
    '- `*-markdown-spec` and `*-github-spec`: the inputs of the examples of both Markdown specifications, taken from the',
    '  tests of the crate pulldown-cmark 0.13.6 by `tests/record/content/extract-markdown-examples.mjs` (see `CREDITS.md`),',
    '  and made-up cases of the GitHub extensions those leave out. Only the inputs come from there.',
    '- `*-articles`: 200 made-up long articles, the same in every run (`tests/record/content/articles.mjs`).',
    '- `content-hash.json` takes the draft as JSON text, parsed by the old code, so `1200.0`, `1.2e3` and `-0` stand as sent.',
    '- `old-*`: an old test file run as it is; one case per call it made to the functions it tests. `input` is',
    '  `[function, arguments]`; a function handed over (the nofollow rule) stands as `{"calls": [[arguments, answer]]}`',
    '  in the order the old code asked it.', '',
    '| File | Cases |', '|---|---:|', ...rows, '',
    'What the cases show, counted by the generator, which stops when a count is under its floor (`tests/record/content/coverage.mjs`):', '',
    '| File | Shows | Cases |', '|---|---|---:|', ...shows, '', ...changedSince, ''].join('\n');
}

export default async function writeFiles(tools) {
  const { counts, shown } = await renderFiles(tools);
  Object.assign(counts, await oldUnitTestFiles(tools, oldUnitTests));
  tools.file('README.md', readme(counts, shown));
}
