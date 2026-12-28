// A writing model the tests load as an operator module. Each test sets globalThis.testWriter.answer.
module.exports = {
  version: 1,
  id: 'test-writer',
  name: 'Test writer',
  credentialFields: [{ name: 'apiKey', label: 'API key', secret: true, required: true }],
  configured: context => Boolean(context.credentials && context.credentials.apiKey),
  async complete(request, context) {
    globalThis.testWriter.requests.push({ request, key: context.credentials.apiKey });
    return globalThis.testWriter.answer(request);
  },
};
