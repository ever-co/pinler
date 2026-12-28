import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { sourceTools } from './fixtures/source-tools.mjs';

const hosted = 'https://mcp.pinler.com/mcp';
const root = new URL('../../../', import.meta.url);
const plugin = new URL('packages/agent-skill/', root);
const sources = new URL('../src/', import.meta.url);
const app = new URL('../', import.meta.url);
// A Windows checkout may turn the file's line endings into CRLF; the sections are found by their LF headings.
const skill = readFileSync(new URL('skills/pinler/SKILL.md', plugin), 'utf8').replace(/\r\n/g, '\n');

function readJson(base, path) {
  return JSON.parse(readFileSync(new URL(path, base), 'utf8'));
}

function readTomlTables(text) {
  const tables = {};
  let current;
  for (const line of text.split(/\r?\n/)) {
    const header = /^\[([^\]]+)\]$/.exec(line.trim());
    if (header) {
      current = {};
      tables[header[1]] = current;
      continue;
    }
    const pair = /^([a-z_]+)\s*=\s*(".*")$/.exec(line.trim());
    if (pair && current) current[pair[1]] = JSON.parse(pair[2]);
  }
  return tables;
}

function namedTools(text) {
  const names = [...text.matchAll(/`([a-z]+(?:_[a-z]+)+)`/g)].map((match) => match[1]);
  return [...new Set(names)];
}

function section(text, heading) {
  const start = text.indexOf('\n## ' + heading + '\n');
  assert.notEqual(start, -1, 'missing section ' + heading);
  const end = text.indexOf('\n## ', start + 1);
  if (end === -1) return text.slice(start);
  return text.slice(start, end);
}

function costlyTools() {
  const registrations = readdirSync(sources)
    .filter((file) => file.endsWith('.ts'))
    .flatMap((file) => readFileSync(new URL(file, sources), 'utf8').split('registerTool(').slice(1));
  const costly = registrations.filter((text) => /incur usage charges|spends tokens/.test(text));
  return costly.map((text) => /^\s*'([a-z_]+)'/.exec(text)[1]);
}

test('the skill names only tools the MCP server registers', () => {
  const registered = new Set(sourceTools());
  const named = namedTools(skill);
  assert.ok(named.length > 40);
  assert.deepEqual(named.filter((name) => !registered.has(name)), []);
});

test('the skill declares a name matching its folder and says when to use it', () => {
  const frontmatter = /^---\r?\n([\s\S]*?)\r?\n---\r?\n/.exec(skill)?.[1] ?? '';
  const name = /^name: (.+)$/m.exec(frontmatter)?.[1];
  const description = /^description: (.+)$/m.exec(frontmatter)?.[1] ?? '';
  assert.equal(name, 'pinler');
  assert.ok(description.includes('Use when'));
  assert.ok(description.length <= 1024);
});

test('every tool that can cost money is named where the skill asks before spending', () => {
  const costly = costlyTools();
  assert.ok(costly.includes('run_research'));
  const spending = namedTools(section(skill, 'Spending'));
  assert.deepEqual(costly.filter((name) => !spending.includes(name)), []);
});

test('the Claude Code marketplace installs the plugin from its package', () => {
  const manifest = readJson(plugin, '.claude-plugin/plugin.json');
  const marketplace = readJson(root, '.claude-plugin/marketplace.json');
  assert.equal(manifest.name, 'pinler');
  assert.equal(marketplace.name, 'pinler');
  assert.ok(marketplace.owner.name);
  const entry = marketplace.plugins.find((item) => item.name === manifest.name);
  assert.equal(entry?.source, './packages/agent-skill');
});

test('the Claude Code plugin reaches the hosted MCP resource with the workspace key', () => {
  const server = readJson(plugin, '.mcp.json').mcpServers.pinler;
  assert.equal(server.type, 'http');
  assert.equal(server.url, '${PINLER_MCP_URL:-' + hosted + '}');
  assert.deepEqual(server.headers, { Authorization: 'Bearer ${PINLER_WORKSPACE_KEY}' });
});

test('server.json describes the hosted streamable HTTP server for the MCP registry', () => {
  const server = readJson(app, 'server.json');
  const { version } = readJson(app, 'package.json');
  const reported = /new McpServer\(\{ name: 'ever-pinler', version: '([^']+)' \}\)/.exec(
    readFileSync(new URL('main.ts', sources), 'utf8'),
  )?.[1];
  assert.match(server.$schema, /^https:\/\/static\.modelcontextprotocol\.io\/schemas\/\d{4}-\d{2}-\d{2}\/server\.schema\.json$/);
  assert.equal(server.name, 'io.github.ever-co/pinler');
  assert.ok(server.description.length >= 1);
  assert.ok(server.description.length <= 100);
  assert.equal(server.version, version);
  assert.equal(server.version, reported);
  assert.equal(server.remotes.length, 1);
  const [remote] = server.remotes;
  assert.equal(remote.type, 'streamable-http');
  assert.equal(remote.url, hosted);
  const authorization = remote.headers.find((header) => header.name === 'Authorization');
  assert.equal(authorization?.value, 'Bearer {workspace_key}');
  assert.equal(authorization.isSecret, true);
  assert.equal(authorization.variables.workspace_key.isSecret, true);
});

test('the Codex snippet reaches the hosted MCP resource with the workspace key', () => {
  const config = readFileSync(new URL('codex/config.toml', plugin), 'utf8');
  const server = readTomlTables(config)['mcp_servers.pinler'];
  assert.deepEqual(server, { url: hosted, bearer_token_env_var: 'PINLER_WORKSPACE_KEY' });
});

test('the Cursor snippet reaches the hosted MCP resource with the workspace key', () => {
  const server = readJson(plugin, 'cursor/mcp.json').mcpServers.pinler;
  assert.equal(server.url, hosted);
  assert.deepEqual(server.headers, { Authorization: 'Bearer ${env:PINLER_WORKSPACE_KEY}' });
});
