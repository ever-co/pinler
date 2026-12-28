import assert from 'node:assert/strict';

// Only the isolated Nest process running the transport acceptance test loads this module.
globalThis.fetch = async (url, init) => {
  const { origin, pathname, searchParams } = new URL(url);
  if (origin === 'https://serpapi.com') {
    assert.equal(pathname, '/search.json');
    assert.equal(searchParams.get('api_key'), 'answer-fixture');
    const meta = { search_metadata: { status: 'Success' } };
    if (searchParams.get('engine') === 'google') {
      assert.equal(searchParams.get('q'), 'Transport overview?');
      return Response.json({ ...meta, ai_overview: { page_token: 'fixture-continuation' } });
    }
    assert.equal(searchParams.get('engine'), 'google_ai_overview');
    assert.equal(searchParams.get('page_token'), 'fixture-continuation');
    return Response.json({ ...meta, ai_overview: { text_blocks: [{ snippet: 'An observed result.' }] } });
  }
  assert.equal(origin, 'https://api.dataforseo.com');
  assert.equal(init.method, 'POST');
  assert.equal(init.headers.authorization, 'Basic ' + Buffer.from('fixture:local-only').toString('base64'));
  const batch = JSON.parse(init.body);
  assert.equal(batch.length, 1);
  const [params] = batch;
  const geo = { location_code: 2724, language_code: 'en' };
  const target = 'example.org',
    competitor = 'other.example';
  const keyword = {
    keyword: 'reusable packing case',
    keyword_info: {
      search_volume: 0,
      cpc: 1.25,
      last_updated_time: '2025-02-04 00:00:00 +00:00',
    },
    keyword_properties: { keyword_difficulty: 47 },
    search_intent_info: { main_intent: 'commercial' },
  };
  const list = (items, extra = {}) => ({ total_count: 40, items_count: items.length, items, ...extra });
  let result,
    status = 20000;
  switch (pathname) {
    case '/v3/dataforseo_labs/google/keyword_ideas/live':
      assert.deepEqual(params, { keywords: [params.keywords[0]], ...geo, limit: 50 });
      if (params.keywords[0] === 'no matching row') {
        status = 40102;
        result = null;
      } else if (params.keywords[0] === 'invalid supplier task') {
        status = 40501;
        result = null;
      } else result = [list([keyword], geo)];
      break;
    case '/v3/dataforseo_labs/google/domain_rank_overview/live':
      assert.deepEqual(params, { target, ...geo });
      result = [
        list([{ metrics: { organic: { count: 13, etv: 21.4, estimated_paid_traffic_cost: 2.75 } } }], geo),
      ];
      break;
    case '/v3/dataforseo_labs/google/competitors_domain/live':
      assert.deepEqual(params, { target, ...geo, item_types: ['organic'], limit: 30 });
      result = [list([{ domain: competitor, intersections: 12, avg_position: 9.5 }], geo)];
      break;
    case '/v3/dataforseo_labs/google/domain_intersection/live':
      assert.deepEqual(params, {
        target1: competitor,
        target2: target,
        intersections: false,
        item_types: ['organic'],
        ...geo,
        order_by: ['keyword_data.keyword_info.search_volume,desc'],
        limit: 50,
      });
      result = [
        list(
          [
            {
              keyword_data: keyword,
              first_domain_serp_element: {
                type: 'organic',
                rank_group: 3,
                rank_absolute: 4,
                url: 'https://other.example/products',
              },
              second_domain_serp_element: null,
            },
          ],
          geo,
        ),
      ];
      break;
    case '/v3/backlinks/summary/live':
      assert.deepEqual(params, { target, include_subdomains: true, backlinks_status_type: 'live' });
      result = [
        { target, backlinks: 16, referring_domains: 3, referring_main_domains: 2, broken_backlinks: 0, rank: 37 },
      ];
      break;
    case '/v3/backlinks/backlinks/live':
      assert.deepEqual(params, {
        target,
        include_subdomains: true,
        backlinks_status_type: 'live',
        mode: 'as_is',
        limit: 50,
      });
      result = [
        list([
          {
            type: 'backlink',
            item_type: 'anchor',
            domain_from: 'guide.example',
            url_from: 'https://guide.example/resources',
            url_to: 'https://example.org/case',
            anchor: 'packing',
            dofollow: false,
          },
        ]),
      ];
      break;
    case '/v3/backlinks/domain_intersection/live':
      assert.deepEqual(params, {
        targets: { 1: competitor },
        exclude_targets: [target],
        include_subdomains: true,
        backlinks_status_type: 'live',
        limit: 50,
      });
      result = [list([{ domain_intersection: { 1: { target: 'guide.example', backlinks: 9 } } }])];
      break;
    default:
      throw new Error('Unrecognized isolated supplier endpoint.');
  }
  return Response.json({
    status_code: 20000,
    cost: 8.99,
    tasks: [
      {
        id: 'task-' + pathname.split('/').at(-2),
        status_code: status,
        cost: status === 20000 ? 0.0123 : 0,
        result,
      },
    ],
  });
};
