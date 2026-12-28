// Records usage units from supplied data without network access.
module.exports = {
  id: 'metered-sample',
  version: 1,
  name: 'Local measurement fixture',
  configured: () => true,
  operations: {
    measure: {
      metered: true,
      metering: 'per-call',
      description: 'Measure supplied samples.',
      fields: [
        { name: 'samples', label: 'Number of samples', type: 'number', required: true },
        { name: 'term', label: 'Research term', type: 'text', required: true }
      ]
    }
  },
  planMeteredCalls(_capability, { samples }) {
    if (!Number.isInteger(samples) || samples < 1 || samples > 5) throw Error('Enter one to five samples.');
    return samples;
  },
  async run(_capability, { samples, term }) {
    return {
      observations: [{ kind: 'local-measurement', label: term, value: samples }],
      recommendations: []
    };
  }
};
