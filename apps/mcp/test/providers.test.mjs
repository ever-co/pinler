import assert from 'node:assert/strict';
import { test } from 'node:test';
import { connectionLink } from '../dist/providers.js';

test('connection link points to the provider in the workspace', () => {
  const link = connectionLink('https://app.example.com', 'serpapi');
  assert.equal(link, 'https://app.example.com/providers#provider-serpapi');
});

test('connection link falls back when the workspace address is missing or not a URL', () => {
  assert.equal(connectionLink(undefined, 'serpapi'), null);
  assert.equal(connectionLink('app.example.com', 'serpapi'), null);
  assert.equal(connectionLink('localhost:4311', 'serpapi'), null);
});
