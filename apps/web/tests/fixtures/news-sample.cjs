// Offline news search for the integrated browser suite. Every search finds the same three stories.
const stories = [
  { title: 'Salons add deposits as no-shows climb', url: 'https://news.example.com/salons-deposits',
    publisher: 'Example News', publishedAt: '2026-12-07T08:00:00Z' },
  { title: 'Acme Salons opens its hundredth shop', url: 'https://trade.example.org/acme',
    publisher: 'Trade Weekly', publishedAt: '2026-12-06T10:00:00Z' },
  { title: 'Barbers try waiting lists for walk-in clients', url: 'https://city.example.com/waiting-lists',
    publisher: null, publishedAt: null },
];
module.exports = {
  version: 1, id: 'news-sample', name: 'Sample news', configured: () => true,
  operations: {
    news: { description: 'Read sample news stories', metered: false, fields: [
      { name: 'query', label: 'Search phrase', type: 'text', required: true },
      { name: 'order', label: 'Order', type: 'select', options: ['most relevant', 'newest first'] },
    ] },
  },
  async run(_capability, input) {
    const order = input.order ?? 'most relevant';
    return { observations: [
      { kind: 'news-search', label: input.query, value: stories.length, details: { order } },
      ...stories.map(story => ({ kind: 'news', label: story.title, value: order, url: story.url,
        details: { publisher: story.publisher, publishedAt: story.publishedAt } })),
    ], recommendations: [] };
  },
};
