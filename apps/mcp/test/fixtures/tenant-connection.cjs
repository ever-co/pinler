// Provider with one secret and one plain credential field, for the MCP provider settings tools.
module.exports = {
  version: 1, id: 'tenant-connection-fixture', name: 'Tenant connection fixture',
  credentialFields: [
    { name: 'apiKey', label: 'API key', secret: true },
    { name: 'model', label: 'Model', secret: false },
  ],
  configured: ({ credentials }) => Boolean(credentials?.apiKey),
  operations: { sample: { description: 'Read from a configured connection', metered: false, fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
