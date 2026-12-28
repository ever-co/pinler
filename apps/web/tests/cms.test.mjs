import assert from 'node:assert/strict';
import test from 'node:test';
import { cmsSyncLine, connectionLine } from '../src/lib/publishing.ts';

const connection = { id: 'c1', kind: 'wordpress', siteUrl: 'https://blog.example.com', login: 'editor', publishAs: 'publish',
  enabled: true, createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z' };
const sync = { id: 's1', connectionId: 'c1', articleId: 'a1', articleTitle: 'How to cut salon no-shows', event: 'article.published',
  revision: 2, state: 'queued', attempts: 0, availableAt: '2026-12-08T10:00:00Z', error: null, remoteId: null, remoteUrl: null,
  sentAt: null, createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z' };

test('a connection line says who posts and whether posts go live', () => {
  assert.equal(connectionLine(connection), 'WordPress, as editor. Posts go live when you publish here.');
  assert.equal(connectionLine({ ...connection, kind: 'ghost', login: null, publishAs: 'draft' }),
    'Ghost. Posts wait as drafts for you to publish on the site.');
  assert.equal(connectionLine({ ...connection, enabled: false }), 'Off. Changes are not sent while it is off.');
});

test('a sync line says what the site has now', () => {
  assert.equal(cmsSyncLine(sync), 'Published "How to cut salon no-shows": waiting to be sent.');
  assert.equal(cmsSyncLine({ ...sync, state: 'sent', remoteId: '40' }), 'Published "How to cut salon no-shows": the site has the post.');
  assert.equal(cmsSyncLine({ ...sync, event: 'article.unpublished', state: 'sent' }),
    'Unpublished "How to cut salon no-shows": the post is a draft again.');
  assert.equal(cmsSyncLine({ ...sync, event: 'article.unpublished', state: 'unchanged' }),
    'Unpublished "How to cut salon no-shows": the post already matches it.');
  const refused = { ...sync, state: 'failed', attempts: 1, error: 'WordPress refused the saved credentials.' };
  assert.equal(cmsSyncLine(refused), 'Published "How to cut salon no-shows": not sent. WordPress refused the saved credentials.');
});
