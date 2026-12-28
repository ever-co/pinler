import assert from 'node:assert/strict';
import { test } from 'node:test';
import { z } from 'zod';
import { registerMentions } from '../dist/mentions.js';

const projectId = '4f9c2a1e-8b7d-4c3a-9e2f-1a2b3c4d5e6f';

function registered() {
  const tools = new Map();
  const calls = [];
  const server = { registerTool: (name, config, callback) => tools.set(name, { config, callback }) };
  registerMentions(server, async (path, body, key, method) => {
    calls.push({ path, body, method });
    return { content: [] };
  });
  return { tools, calls };
}

// The arguments as the server reads them: the tool's input schema keeps only the fields it declares.
async function call(tool, args) {
  const parsed = z.object(tool.config.inputSchema).parse(args);
  return tool.callback(parsed);
}

test('the tracking preview is described as scheduling nothing, not as changing nothing', () => {
  const { tools } = registered();
  const { description } = tools.get('track_buyer_questions').config;
  assert.match(description, /Without confirm it schedules nothing/);
  assert.doesNotMatch(description, /only returns|changes nothing/);
});

test('confirming buyer question tracking sends the revision from the preview', async () => {
  const { tools, calls } = registered();
  const track = tools.get('track_buyer_questions');
  assert.match(track.config.description, /pass the revision from the preview/);
  await call(track, { projectId, providerId: 'brave-answers', intervalMinutes: 20160, confirm: true, revision: 3 });
  assert.deepEqual(calls, [{ path: '/projects/' + projectId + '/buyer-questions/track',
    body: { providerId: 'brave-answers', intervalMinutes: 20160, confirm: true, revision: 3 }, method: undefined }]);
});
