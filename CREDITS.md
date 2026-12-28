# Credits

Ever Pinler is licensed under Apache-2.0. Some files started as code of other projects. They keep the notice of
their origin in their first lines. The table lists third-party sources.

| File | Taken from | Licence | What changed |
|---|---|---|---|
| `.specify/UPSTREAM-LICENSE` | [GitHub Spec Kit](https://github.com/github/spec-kit) 1.4.5, Copyright GitHub, Inc. | [MIT](.specify/UPSTREAM-LICENSE) | The specifications use its templates and the project includes its setup scripts and agent skills. |
| `crates/contracts/projects-api/src/host_name.rs` | [validatorjs/validator.js](https://github.com/validatorjs/validator.js) 13.15, `isFQDN` | MIT, see `LICENSES/MIT-validator.js.txt` | the rule written anew in Rust |
| `crates/libs/text-rules/src/address.rs` | [validatorjs/validator.js](https://github.com/validatorjs/validator.js) 13.15, `isEmail`, `isURL`, `isFQDN`, `isIP` | MIT, see `LICENSES/MIT-validator.js.txt` | the rules written anew in Rust, only with the options the product uses |
| `crates/libs/article-output/src/markdown/mod.rs` and the files next to it | [micromark](https://github.com/micromark/micromark) 4.0.3, `lib/compile.js`, and the HTML writers of its GitHub extensions | MIT, see `LICENSES/MIT-micromark.txt` | the rules of the HTML output written anew in Rust, over the tree of the crate `markdown` |
| `crates/modules/templates/data/words.en.yaml`, the spam list | [Apache SpamAssassin](https://github.com/apache/spamassassin), `rules/20_phrases.cf` | Apache-2.0 | 22 phrases that its rules look for, each with the name of the rule; no pattern was taken |
| `crates/modules/forms/data/countries.en.yaml` and the nine other languages next to it | [Unicode CLDR](https://github.com/unicode-org/cldr) 48, the names of the regions in ten languages | Unicode-3.0, see `LICENSES/Unicode-3.0.txt` | only the names of countries, in the order of the alphabet of each language |
| `packages/kit/ui/src/icon-paths.ts` | [lucide](https://github.com/lucide-icons/lucide) 1.84.0, including drawings from [Feather](https://github.com/feathericons/feather) | ISC, MIT | every drawing written as one path |
| `tests/record/content/markdown-examples.json` | [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark) 0.13.6, `tests/suite`: the Markdown inputs of the examples of the Markdown specification and of its GitHub extensions, whose text is CC BY-SA 4.0 | MIT, see `LICENSES/MIT-pulldown-cmark.txt` | only the inputs kept, the expected HTML left out; the old code writes the outputs |
