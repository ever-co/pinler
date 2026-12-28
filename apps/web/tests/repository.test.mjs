import assert from 'node:assert/strict';
import test from 'node:test';
import { articleFileExample, canSendAgain, syncLine } from '../src/lib/publishing.ts';

const sync = { id: 's1', articleId: 'a1', articleTitle: 'How to cut salon no-shows', event: 'article.published',
  revision: 2, repository: 'acme/website', path: 'content/blog/salon-no-shows.md', previousPath: null, branch: null,
  pullRequestNumber: null, pullRequestUrl: null, state: 'queued', attempts: 0, availableAt: '2026-12-08T10:00:00Z',
  error: null, sentAt: null, createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z' };

test('a sync line names the pull request that carries the change', () => {
  assert.equal(syncLine(sync), 'Published "How to cut salon no-shows": waiting to be sent.');
  assert.equal(syncLine({ ...sync, state: 'opened', pullRequestNumber: 12 }),
    'Published "How to cut salon no-shows": pull request #12 on acme/website carries it.');
  assert.equal(syncLine({ ...sync, event: 'article.unpublished', state: 'unchanged' }),
    'Unpublished "How to cut salon no-shows": the repository already matches it.');
  const refused = { ...sync, state: 'failed', attempts: 1, error: 'The account maker cannot push to acme/website.' };
  assert.equal(syncLine(refused), 'Published "How to cut salon no-shows": not sent. The account maker cannot push to acme/website.');
  assert.equal(canSendAgain(refused), true);
  assert.equal(canSendAgain({ ...sync, state: 'sending' }), false);
});

test('the file example follows the folder and the file type', () => {
  assert.equal(articleFileExample({ folder: 'content/blog', extension: 'mdx' }), 'content/blog/my-article.mdx');
  assert.equal(articleFileExample({ folder: '', extension: 'md' }), 'my-article.md');
});
