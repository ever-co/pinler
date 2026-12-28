import assert from 'node:assert/strict';
import { test } from 'node:test';
import { nofollowRule } from '../dist/external-links.js';

const marked = (rule, address) => rule(new URL(address));

test('links stay followed until the choice is on, then only the project and the chosen sites do', () => {
  assert.equal(nofollowRule({ nofollowExternalLinks: false, followedDomains: [] }, 'slotwise.example.com'), undefined);
  const rule = nofollowRule({ nofollowExternalLinks: true, followedDomains: ['partner.example'] }, 'slotwise.example.com');
  assert.equal(marked(rule, 'https://slotwise.example.com/pricing'), false);
  assert.equal(marked(rule, 'https://blog.slotwise.example.com/a'), false);
  assert.equal(marked(rule, 'https://docs.partner.example/guide'), false);
  assert.equal(marked(rule, 'https://research.example/no-shows'), true);
  assert.equal(marked(rule, 'https://notpartner.example/'), true);
});

test('a domain written with non-ASCII letters matches the links to it', () => {
  const rule = nofollowRule({ nofollowExternalLinks: true, followedDomains: ['bücher.example'] }, 'café.example');
  assert.equal(marked(rule, 'https://bücher.example/a'), false);
  assert.equal(marked(rule, 'https://www.café.example/menu'), false);
  assert.equal(marked(rule, 'https://other.example/'), true);
});
