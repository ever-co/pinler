import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { toolRegistry } from '../dist/integration-tools.js';
import { createServer } from 'node:http';
import { publicToolRequest, registerPublicTools } from '../dist/public-tools.js';

test('free tools are offered to read-only keys and call the public routes', async (t) => {
  const server = new McpServer({ name: 'public-tools-test', version: '1' });
  const client = new Client({ name: 'public-tools-client', version: '1' });
  t.after(() => client.close());
  t.after(() => server.close());
  const calls = [];
  registerPublicTools(toolRegistry(server, 'read'), async (path, body) => {
    calls.push({ path, body });
    return { content: [{ type: 'text', text: '{}' }] };
  });
  const [serverSide, clientSide] = InMemoryTransport.createLinkedPair();
  await server.connect(serverSide);
  await client.connect(clientSide);
  const { tools } = await client.listTools();
  assert.deepEqual(tools.map((tool) => tool.name).sort(), [
    'analyze_readability', 'build_structured_data', 'check_broken_links', 'check_canonical', 'check_keyword_difficulty',
    'check_robots_txt', 'extract_page_outline', 'extract_sitemap_urls', 'get_crawler_identity', 'list_public_tools',
    'suggest_meta_descriptions', 'suggest_titles',
  ]);
  assert.ok(tools.every((tool) => tool.annotations?.readOnlyHint === true));
  await client.callTool({ name: 'extract_page_outline', arguments: { url: 'https://example.com/a?b=c&d' } });
  await client.callTool({ name: 'check_broken_links', arguments: { url: 'example.com', scope: 'site', pages: 3 } });
  await client.callTool({ name: 'build_structured_data', arguments: { kind: 'faq', fields: { items: [{ question: 'Q?', answer: 'A.' }] } } });
  await client.callTool({ name: 'check_keyword_difficulty', arguments: { keywords: ['time tracking'] } });
  assert.deepEqual(calls, [
    { path: '/public-tools/outline?url=https%3A%2F%2Fexample.com%2Fa%3Fb%3Dc%26d', body: undefined },
    { path: '/public-tools/broken-links?url=example.com&scope=site&pages=3', body: undefined },
    { path: '/public-tools/structured-data', body: { kind: 'faq', fields: { items: [{ question: 'Q?', answer: 'A.' }] } } },
    { path: '/public-tools/keyword-difficulty', body: { keywords: ['time tracking'] } },
  ]);
  const refused = await client.callTool({ name: 'check_broken_links', arguments: { url: 'example.com', pages: 11 } });
  assert.equal(refused.isError, true);
  assert.equal(calls.length, 4);
});

test('passes the reason and retry time of a refused free tool call to the agent', async (t) => {
  const seen = [];
  const api = createServer((req, res) => {
    let raw = '';
    req.on('data', (chunk) => (raw += chunk));
    req.on('end', () => {
      seen.push({ method: req.method, url: req.url, authorization: req.headers.authorization, body: raw });
      if (req.url.startsWith('/v1/public-tools/outline')) {
        res.writeHead(422, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ statusCode: 422, message: 'Only public web pages on ports 80 and 443 can be checked.' }));
        return;
      }
      if (req.url === '/v1/public-tools/title-ideas') {
        res.writeHead(429, { 'content-type': 'application/json', 'retry-after': '120' });
        res.end(JSON.stringify({ statusCode: 429, message: 'You have run 10 of these checks in an hour.' }));
        return;
      }
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ text: 'User-agent: *', issues: [] }));
    });
  });
  await new Promise((resolve) => api.listen(0, '127.0.0.1', resolve));
  t.after(() => api.close());
  const request = publicToolRequest('http://127.0.0.1:' + api.address().port + '/v1', 'Bearer agent-token');
  const answered = await request('/public-tools/robots-txt', { text: 'User-agent: *' });
  assert.deepEqual(JSON.parse(answered.content[0].text), { text: 'User-agent: *', issues: [] });
  await assert.rejects(request('/public-tools/outline?url=http%3A%2F%2F10.0.0.1%2F'), /^Error: Only public web pages on ports 80 and 443 can be checked.$/);
  await assert.rejects(request('/public-tools/title-ideas', { keyword: 'garden' }), /^Error: You have run 10 of these checks in an hour. Retry after 120 seconds.$/);
  assert.deepEqual(seen.map((call) => [call.method, call.authorization, call.body]), [
    ['POST', 'Bearer agent-token', '{"text":"User-agent: *"}'],
    ['GET', 'Bearer agent-token', ''],
    ['POST', 'Bearer agent-token', '{"keyword":"garden"}'],
  ]);
});

test('refuses an empty crawler name before calling the robots.txt route', async (t) => {
  const server = new McpServer({ name: 'public-tools-crawlers', version: '1' });
  const client = new Client({ name: 'public-tools-crawlers-client', version: '1' });
  t.after(() => client.close());
  t.after(() => server.close());
  const calls = [];
  registerPublicTools(toolRegistry(server, 'read'), async (path, body) => {
    calls.push({ path, body });
    return { content: [{ type: 'text', text: '{}' }] };
  });
  const [serverSide, clientSide] = InMemoryTransport.createLinkedPair();
  await server.connect(serverSide);
  await client.connect(clientSide);
  const text = 'User-agent: *\nDisallow: /cart\n';
  const refused = await client.callTool({ name: 'check_robots_txt', arguments: { text, crawlers: ['Googlebot', ''] } });
  assert.equal(refused.isError, true);
  assert.equal(calls.length, 0);
  await client.callTool({ name: 'check_robots_txt', arguments: { text, crawlers: ['Googlebot'] } });
  assert.deepEqual(calls, [{ path: '/public-tools/robots-txt', body: { text, crawlers: ['Googlebot'] } }]);
});
