import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { toolRegistry } from '../dist/integration-tools.js';

const toolNames = ['list_projects', 'get_project', 'list_estimates', 'run_research', 'run_watch', 'list_agency_reports'];
const readTools = ['list_projects', 'get_project', 'list_estimates'];

for (const [scope, expected] of [
  [undefined, toolNames],
  ['read', readTools],
  ['research', [...readTools, 'run_research', 'run_watch']],
]) {
  test(`tool discovery and execution for ${scope ?? 'workspace'} credentials`, async (t) => {
    const server = new McpServer({ name: 'scope-test', version: '1' });
    const client = new Client({ name: 'scope-client', version: '1' });
    t.after(() => client.close());
    t.after(() => server.close());
    const registry = toolRegistry(server, scope);
    const executed = [];
    for (const name of toolNames) {
      registry.registerTool(name, { description: name }, async () => {
        executed.push(name);
        return { content: [{ type: 'text', text: name }] };
      });
    }
    const [serverSide, clientSide] = InMemoryTransport.createLinkedPair();
    await server.connect(serverSide);
    await client.connect(clientSide);
    const { tools } = await client.listTools();
    assert.deepEqual(tools.map((tool) => tool.name).sort(), [...expected].sort());
    for (const name of toolNames) {
      const result = await client.callTool({ name });
      if (expected.includes(name)) assert.deepEqual(result.content, [{ type: 'text', text: name }]);
      else assert.equal(result.isError, true);
    }
    assert.deepEqual(executed, expected);
  });
}
