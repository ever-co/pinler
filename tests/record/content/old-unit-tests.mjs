// SPDX-License-Identifier: Apache-2.0
// The old unit tests of content whose functions need no database, run as they are, with every call they made to the
// functions they test written down under the name of the test.
import { callLines, recordOldTest } from './old-calls.mjs';
import { caseFile } from './cases.mjs';

const providers = '../dist/index.js';

export const oldUnitTests = [
  { file: 'old-article-html', test: 'packages/providers/test/article-html.test.mjs', from: ['packages/providers/src/article-html.ts'],
    imports: { [providers]: ['articleHtml', 'escapeHtml', 'toolDocument', 'toolFrame', 'toolFrameAttributes', 'toolOffset', 'youtubeVideoId'] } },
  { file: 'old-article-file', test: 'apps/api/test/article-file.test.mjs', from: ['apps/api/src/article-file.ts'],
    imports: { '../dist/article-file.js': ['articleFile', 'articlePath', 'checkedBranch', 'checkedFolder', 'checkedRepository', 'gitBlobSha',
      'mdxSafe', 'syncBranch', 'writtenDate'], '@ever-pinler/providers': ['toolDocument'] } },
];

export async function oldUnitTestFiles(tools, list) {
  const counts = {};
  for (const { file, test, from, imports } of list) {
    const recorded = await recordOldTest(tools.oldPath(''), test, imports);
    const lines = callLines(recorded);
    tools.file(file + '.json', caseFile([test, ...from], lines));
    counts[file] = lines.length + ' calls in ' + recorded.length + ' tests';
  }
  return counts;
}
