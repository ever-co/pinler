import type { Input, Observation, Result } from './contracts.js';
import { num, obj, rows, safeLink, str, type Row } from './vendor-utils.js';

const counts = ['backlinks', 'referring_domains', 'referring_main_domains', 'broken_backlinks'];
// The supplier's own domain rank, computed over its backlink index on its default scale: the request leaves the scale unset.
const rankScale: [number, number] = [0, 1000];

function invalid(): never {
  throw new Error('The supplier returned an incomplete or inconsistent commercial research result.');
}

function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function rankScore(value: unknown): number | null {
  if (typeof value !== 'number' || !Number.isFinite(value)) return null;
  const [lowest, highest] = rankScale;
  const inScale = value >= lowest && value <= highest;
  if (!inScale) return null;
  return value;
}

function label(value: unknown): string {
  return str(value).trim() || invalid();
}

function metricUnit(key: string) {
  if (key === 'etv') return 'estimated-visits-per-month';
  if (key === 'estimated_paid_traffic_cost') return 'estimated-USD-per-month';
  if (/^(pos_\d+(_\d+)?|count|is_(new|up|down|lost))$/.test(key)) return 'keywords';
  return null;
}

function resultData(task: Row) {
  if (task.status_code === 40102) {
    if (task.result != null && !(Array.isArray(task.result) && task.result.length === 0)) invalid();
    return {};
  }
  const results = rows(task.result);
  if (!Array.isArray(task.result) || task.result.length !== 1 || results.length !== 1) invalid();
  return results[0];
}

function resultItems(data: Row) {
  const list = data.items;
  const supplied = count(data.items_count);
  if (data.items_count != null && supplied === null) invalid();
  if (list === null && supplied === 0) return [];
  const items = rows(list);
  if (
    !Array.isArray(list) ||
    items.length !== list.length ||
    (supplied !== null && supplied !== items.length)
  )
    invalid();
  return items;
}

function checkTargeting(request: Input, data: Row) {
  for (const key of ['target', 'target1', 'target2', 'language_code', 'location_code']) {
    if (request[key] !== undefined && data[key] != null && request[key] !== data[key]) invalid();
  }
  if (request.targets && data.targets != null) {
    const requested = Object.entries(obj(request.targets));
    const returned = obj(data.targets);
    if (
      requested.length !== Object.keys(returned).length ||
      requested.some(([key, value]) => value !== returned[key])
    )
      invalid();
  }
}

export function commercialResearch(cap: string, request: Input, task: Row): Result {
  const noMatches = task.status_code === 40102;
  const data = resultData(task);
  checkTargeting(request, data);
  const summary = cap === 'backlinks';
  const items = noMatches || summary ? [] : resultItems(data);
  const backlinkIndex = summary || cap === 'links' || cap === 'link-gap';
  const source = {
    taskId: label(task.id),
    scope: backlinkIndex ? 'backlink-index' : 'google-search-market',
    ...(!backlinkIndex && { location: num(data.location_code), language: str(data.language_code) || null }),
  };
  const observations: Observation[] = [];
  const recommendations: Result['recommendations'] = [];
  if (summary && !noMatches) {
    if (!counts.some((key) => key in data)) invalid();
    for (const key of counts) {
      observations.push({
        kind: 'link-metric',
        label: key.replaceAll('_', ' '),
        value: count(data[key]),
        details: {
          ...source,
          target: request.target,
          metric: key,
          unit: key.includes('domains') ? 'domains' : 'backlinks',
        },
      });
    }
    observations.push({
      kind: 'link-metric',
      label: 'domain rank',
      value: rankScore(data.rank),
      details: {
        ...source,
        target: request.target,
        metric: 'rank',
        unit: 'score',
        scale: rankScale,
      },
    });
  }
  for (const item of items) {
    switch (cap) {
      case 'keywords':
      case 'keyword-gap': {
        const gap = cap === 'keyword-gap';
        const term = gap ? obj(item.keyword_data) : item;
        const info = obj(term.keyword_info);
        const first = obj(item.first_domain_serp_element);
        if (gap && (first.type !== 'organic' || item.second_domain_serp_element != null)) invalid();
        observations.push({
          kind: gap ? 'keyword-gap' : 'keyword',
          label: label(term.keyword),
          value: count(info.search_volume),
          ...(gap && { url: safeLink(first.url) }),
          details: {
            ...source,
            unit: 'estimated-searches-per-month',
            location: num(term.location_code) ?? source.location,
            language: str(term.language_code) || source.language,
            cpc: num(info.cpc),
            cpcUnit: 'USD-per-click',
            difficulty: num(obj(term.keyword_properties).keyword_difficulty),
            difficultyScale: [0, 100],
            intent: str(obj(term.search_intent_info).main_intent) || null,
            metricsUpdatedAt: str(info.last_updated_time) || null,
            ...(gap && {
              competitor: request.target1,
              excludedTarget: request.target2,
              position: count(first.rank_group),
              absolutePosition: count(first.rank_absolute),
            }),
          },
        });
        break;
      }
      case 'competitors':
        observations.push({
          kind: 'competitor',
          label: label(item.domain),
          value: count(item.intersections),
          details: {
            ...source,
            target: request.target,
            unit: 'shared-organic-keywords',
            averagePosition: num(item.avg_position),
            averagePositionScope: 'intersecting-keywords',
          },
        });
        break;
      case 'domain': {
        if (!Object.hasOwn(obj(item.metrics), 'organic')) invalid();
        for (const [metric, value] of Object.entries(obj(obj(item.metrics).organic))) {
          const unit = metricUnit(metric);
          if (unit || typeof value === 'number')
            observations.push({
              kind: 'domain-metric',
              label: metric,
              value: num(value),
              details: {
                ...source,
                location: num(item.location_code) ?? source.location,
                language: str(item.language_code) || source.language,
                target: request.target,
                unit,
              },
            });
        }
        break;
      }
      case 'links':
        observations.push({
          kind: 'backlink',
          label: label(str(item.domain_from) || item.url_from),
          value: str(item.anchor) || null,
          url: safeLink(item.url_from),
          details: {
            ...source,
            target: safeLink(item.url_to),
            firstSeen: item.first_seen,
            lastSeen: item.last_seen,
            dofollow: item.dofollow,
            linkType: item.item_type,
          },
        });
        break;
      case 'link-gap': {
        const ref = obj(obj(item.domain_intersection)['1']);
        observations.push({
          kind: 'link-gap',
          label: label(ref.target),
          value: count(ref.backlinks),
          details: {
            ...source,
            competitor: obj(request.targets)['1'],
            excludedTargets: request.exclude_targets,
            unit: 'backlinks',
            firstSeen: ref.first_seen,
          },
        });
        break;
      }
    }
  }
  if ((cap === 'keyword-gap' || cap === 'link-gap') && observations.length) {
    recommendations.push({
      title:
        cap === 'keyword-gap'
          ? 'Investigate the leading uncovered queries'
          : 'Review relevant referring domains',
      reason:
        'The supplier found these opportunities in the competing domain profile. Evaluate their relevance to your audience.',
      evidence: observations.slice(0, 5).map((_observation, index) => index),
    });
  }
  const returned = noMatches ? 0 : summary ? 1 : items.length;
  observations.push({
    kind: 'collection-receipt',
    label: 'Supplier requests',
    value: 1,
    details: {
      ...source,
      request,
      status: task.status_code,
      returnedRows: returned,
      rowUnit: summary ? 'summaries' : 'result-rows',
      totalMatchingRows: noMatches ? 0 : count(data.total_count),
    },
  });
  return { observations, recommendations };
}
