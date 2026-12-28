// SPDX-License-Identifier: Apache-2.0
// Who may call the 18 operations of audits and reports in the old code (spec 027, T1031). The parts live in
// tests/record/reports; this folder holds only what they write. The old API runs in this process with sign-in and the
// demo on, over a database of its own on the shared test server, dropped at the end; the mail of the sign-in goes to the
// mailbox stand-in of the old tests.
import { serverVersion, startOldApp } from '../../record/audits/old-app.mjs';
import { authSettings } from '../../record/reports/access.mjs';
import { accessFiles } from '../../record/reports/access-files.mjs';

function readme(counts) {
  return ['# Who may call the operations of audits and reports in the old code', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. The old API ran over PostgreSQL ' + serverVersion + ' (a',
    'database from `template0`, locale `C`, UTF8, time zone UTC) with sign-in and the demo on.', '',
    '- `operations.json`: what each old handler declares: route, guard, the `Cache-Control` header, the scope an',
    '  integration key needs (`integrationAccess`, null: no key may call it), the action a visitor without an account may',
    '  not take (`accountRequired`), and the status it answers with when not the default.',
    '- `access.json`: each caller asks the 18 operations in order on the project of its own workspace (`targets`), after',
    '  the project is set back to one agency report with a live invitation, an approval of the project itself and a link,',
    '  so the answers differ only by who asks. Then the owner asks each operation with an id that is no id or that nobody',
    '  has, and each body with a member too many. Sessions, workspaces of people and keys stand as `<session:name>`,',
    '  `<workspace:name>` and `<integration-key:scope>`; what the old code makes at random as in `agency-scenario.json`',
    '  of `tests/golden/reports`. `as` names an operator key, null for none; `authorization` and `headers` are sent as',
    '  written.', '',
    '| File | Cases |', '|---|---:|', '| `access.json` | ' + counts.access + ' |', ''].join('\n');
}

export default async function writeFiles(tools) {
  const { testMailbox } = await tools.old('apps/api/test/fixtures/account-identity.mjs');
  const mailbox = await testMailbox();
  let counts;
  try {
    const session = await startOldApp(tools, { label: 'access', settings: authSettings(mailbox) });
    try {
      counts = await accessFiles(tools, session, mailbox);
    } finally {
      await session.close();
    }
  } finally {
    await mailbox.close();
  }
  tools.file('README.md', readme(counts));
}
