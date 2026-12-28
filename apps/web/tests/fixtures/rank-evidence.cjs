// Offline supplier for the integrated browser suite. Each keyword selects a recorded response shape.
const captures = {
  'recorded absence': { value: null, details: { state: 'not in returned results', returned: 8 } },
  'legacy empty': { value: null, details: { state: 'not in returned results', returned: 0 } },
  'site listed': { value: null, details: { state: 'found', returned: 2 } },
  'invalid historical position': { value: -3, details: { state: 'found', returned: 2 } },
  'empty results': { value: null, details: { state: 'empty result list', returned: 0 } },
  'partial results': { value: null, details: { state: 'partial result list', returned: 2 } },
  'numeric rank': { value: 5, details: { state: 'found', returned: 6 } }
};
module.exports = {
  version: 1, id: 'rank-archive-fixture', name: 'Archived rank fixture', configured: () => true,
  operations: {
    rank: { description: 'Read a test capture', metered: false, fields: [{ name: 'keyword', label: 'Keyword', type: 'text', required: true }] },
    keywords: { description: 'Read archived keyword observations', metered: false, fields: [] }
  },
  async run(_cap, input) {
    if (_cap === 'keywords') return { observations: [
      { kind: 'keyword-suggestion', label: 'installation guide near me', value: null, details: { country: 'GB', language: 'en' } },
      { kind: 'keyword', label: 'installation guide costs', value: 0 },
    ], recommendations: [] };
    const sample = captures[input.keyword];
    if (!sample) throw new Error('Unknown archived capture');
    return { observations: [
      { kind: 'source', label: 'Source', value: 'Recorded sample' },
      { kind: 'rank', label: input.keyword, ...sample }
    ], recommendations: [] };
  }
};
