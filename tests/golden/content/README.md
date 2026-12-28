# What the old content module writes

Written by `generate.mjs` from the branch `old` (checkout passed via `--old`, commit `1fb25dd2`, built with
`pnpm build`), never by hand, with Node 26.15: `node tests/golden/generate.mjs content`, and `--check` to compare.
Every file names the old files it comes from in `from`.

A file holds `cases` in the form `crates/libs/golden-cases` reads: `input` is the list of values the old function
got, `output` what it answered, or `error` the sentence it refused with. `name` says which case it is.

- `html-*`: input `[markdown, tool, rule]`. The output holds four forms of the article HTML: `player` and `address`
  (videos as players or as bare addresses, no tool, no nofollow), `playerTool` and `addressTool` (the same with the
  mini-tool and the nofollow rule of `rule`, which is `nofollowRule(rule, rule.domain)` of `external-links.ts`).
- `file-*`: input `[fields]`, the fields of `articleFile`. The output holds `md` and `mdx` without the tool, `mdTool`
  and `mdxTool` with `fields.tool`, the git id of each in `ids`, and `toolOffset` of the trimmed Markdown.
- `*-markdown-spec` and `*-github-spec`: the inputs of the examples of both Markdown specifications, taken from the
  tests of the crate pulldown-cmark 0.13.6 by `tests/record/content/extract-markdown-examples.mjs` (see `CREDITS.md`),
  and made-up cases of the GitHub extensions those leave out. Only the inputs come from there.
- `*-articles`: 200 made-up long articles, the same in every run (`tests/record/content/articles.mjs`).
- `content-hash.json` takes the draft as JSON text, parsed by the old code, so `1200.0`, `1.2e3` and `-0` stand as sent.
- `old-*`: an old test file run as it is; one case per call it made to the functions it tests. `input` is
  `[function, arguments]`; a function handed over (the nofollow rule) stands as `{"calls": [[arguments, answer]]}`
  in the order the old code asked it.

| File | Cases |
|---|---:|
| `html-markdown-spec.json` | 652 |
| `html-github-spec.json` | 50 |
| `file-markdown-spec.json` | 652 |
| `file-github-spec.json` | 50 |
| `html-articles.json` | 200 |
| `file-articles.json` | 200 |
| `video-ids.json` | 55 |
| `tool-frame.json` | 6 |
| `escape-html.json` | 10 |
| `nofollow-rule.json` | 104 |
| `tool-offset.json` | 285 |
| `mdx-safe.json` | 370 |
| `content-hash.json` | 18 |
| `git-id.json` | 12 |
| `file-names.json` | 74 |
| `written-date.json` | 19 |
| `old-article-html.json` | 95 calls in 8 tests |
| `old-article-file.json` | 50 calls in 10 tests |

What the cases show, counted by the generator, which stops when a count is under its floor (`tests/record/content/coverage.mjs`):

| File | Shows | Cases |
|---|---|---:|
| `html-markdown-spec.json` | the tool after the opening paragraph | 445 |
| `html-markdown-spec.json` | the tool first | 207 |
| `html-markdown-spec.json` | a link marked nofollow | 8 |
| `file-markdown-spec.json` | the tool after a paragraph in the file | 458 |
| `file-markdown-spec.json` | MDX changed the text | 114 |
| `html-articles.json` | a video becomes a player | 127 |
| `html-articles.json` | a video stays its address | 127 |
| `html-articles.json` | a video line that is no video stays a link | 23 |
| `html-articles.json` | a link marked nofollow | 191 |
| `html-articles.json` | a link to the own site left followed | 124 |
| `html-articles.json` | a link to a followed site left followed | 50 |
| `html-articles.json` | a link to a followed site in other letters left followed | 33 |
| `html-articles.json` | a link to a followed site in other letters marked | 22 |
| `html-articles.json` | the tool first | 8 |
| `html-articles.json` | the tool after the opening paragraph | 192 |
| `html-articles.json` | the tool after a player | 45 |
| `html-articles.json` | the tool in another place for addresses | 46 |
| `html-articles.json` | raw HTML escaped | 188 |
| `html-articles.json` | a table | 55 |
| `html-articles.json` | a task list | 110 |
| `html-articles.json` | a note | 33 |
| `file-articles.json` | the tool first in the file | 8 |
| `file-articles.json` | the tool after a paragraph in the file | 192 |
| `file-articles.json` | MDX escapes braces | 149 |
| `file-articles.json` | MDX escapes less-than | 193 |
| `file-articles.json` | MDX leaves code alone | 94 |
| `file-articles.json` | a cover in the front matter | 133 |
| `file-articles.json` | an updated date in the front matter | 67 |
| `file-articles.json` | no canonical address | 50 |
| `file-articles.json` | line breaks of another kind | 58 |
| `file-articles.json` | space at the start that trim removes | 85 |

## Where Pinler writes something else today

MDX read a `{` or `<` of these articles as code, or could not compile the file. The cases keep what the old code wrote;
`crates/libs/article-output/src/tests/files.rs` names them and holds what is written today.

- `mdx-safe.json`: the nine cases with a mark that has its backslash already. The old code wrote a second one, which
  takes the meaning of the first away.
- `file-markdown-spec.json`: `mdx` and `mdxTool` of `spec_test_12` and `spec_test_14`, for the same reason.
- `file-github-spec.json`: `mdx` and `mdxTool` of `autolink cut at less-than`. The address took the backslash in.

Two more forms have no case here: text behind a code block that opens right behind the marker of a list, and text beside
code between backticks that goes over two lines. For the first one, the article

    - ```js
      a({ b });
      ```

    A chair costs {price}.

ended in `A chair costs {price}.` in the file before, and ends in `A chair costs \{price\}.` today. A file changes only
when its text holds such a mark; the tests of `apps/api/test/article-file.test.mjs` compile them all.
