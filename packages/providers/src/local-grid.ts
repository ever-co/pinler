import { z } from 'zod';
import { textField, type Context, type Input, type Observation, type Operation, type Result } from './contracts.js';
import { num, obj, safeLink, str, type Row } from './vendor-utils.js';

const gridSize = z.enum(['1x1', '3x3']);
const gridInput = z.object({
  keyword: z.string().trim().min(1).max(700),
  placeId: z.string().trim().min(1).max(512).regex(/^\S+$/),
  latitude: z.number().min(-84).max(84),
  longitude: z.number().min(-180).max(180),
  gridSize,
  spacingMeters: z.int().min(100).max(2000).default(500),
  zoom: z.int().min(3).max(21).default(15),
});
type Grid = z.infer<typeof gridInput>;
interface Point { row: number; column: number; latitude: number; longitude: number }

export const localGridOperation: Operation = {
  metered: true,
  metering: 'per-call',
  description: 'Measure a place’s first-page Maps position from one or nine search locations. Each location uses one supplier call.',
  fields: [
    textField('keyword', 'Local search keyword', true),
    textField('placeId', 'Target Maps place ID', true),
    { name: 'latitude', label: 'Center latitude (−84 to 84)', type: 'number', step: 'any', required: true },
    { name: 'longitude', label: 'Center longitude (−180 to 180)', type: 'number', step: 'any', required: true },
    { name: 'gridSize', label: 'Grid size (1 or 9 supplier calls)', type: 'select', required: true, options: gridSize.options },
    { name: 'spacingMeters', label: 'Point spacing in meters (100–2,000)', type: 'number', placeholder: '500' },
    { name: 'zoom', label: 'Map zoom (3–21)', type: 'number', placeholder: '15' },
  ],
};

export function planGrid(input: Input) {
  const parsed = gridInput.safeParse(input);
  if (!parsed.success) throw new Error('Check the local grid inputs: ' +
    [...new Set(parsed.error.issues.map(issue => issue.path.join('.')))].join(', ') + '.');
  return { grid: parsed.data, width: parsed.data.gridSize === '3x3' ? 3 : 1 };
}

// Move from the grid center along a great circle. Rows run north to south and columns west to east.
function pointAt(grid: Grid, width: number, row: number, column: number): Point {
  const radians = Math.PI / 180;
  const mid = (width - 1) / 2;
  const north = (mid - row) * grid.spacingMeters;
  const east = (column - mid) * grid.spacingMeters;
  const distance = Math.hypot(north, east) / 6_371_008.8;
  const bearing = Math.atan2(east, north);
  const start = grid.latitude * radians;
  const end = Math.asin(Math.sin(start) * Math.cos(distance) + Math.cos(start) * Math.sin(distance) * Math.cos(bearing));
  const delta = Math.atan2(Math.sin(bearing) * Math.sin(distance) * Math.cos(start), Math.cos(distance) - Math.sin(start) * Math.sin(end));
  const longitude = (grid.longitude + delta / radians + 540) % 360 - 180;
  return { row: row + 1, column: column + 1, latitude: Number((end / radians).toFixed(6)), longitude: Number(longitude.toFixed(6)) };
}

interface Reading {
  state: 'ranked' | 'matched without position' | 'absent on returned page' | 'unknown' | 'not attempted';
  rank: number | null;
  evidence: Row;
  url?: string;
}
function readPage(data: Row, placeId: string): Reading {
  const evidence: Row = { supplierSearchId: str(obj(data.search_metadata).id) || null };
  if (!Array.isArray(data.local_results))
    return { state: 'unknown', rank: null, evidence: { ...evidence, reason: 'No local results array was supplied.' } };
  const listings = data.local_results.map(obj);
  evidence.returnedListings = listings.length;
  const match = listings.find(row => row.place_id === placeId);
  if (!match) {
    if (listings.some(row => !str(row.place_id).trim()))
      return { state: 'unknown', rank: null, evidence: { ...evidence, reason: 'At least one listing had no place ID.' } };
    return { state: 'absent on returned page', rank: null, evidence };
  }
  const position = num(match.position);
  const rank = position !== null && Number.isSafeInteger(position) && position > 0 ? position : null;
  const location = obj(match.gps_coordinates);
  const latitude = num(location.latitude), longitude = num(location.longitude);
  evidence.listing = {
    placeId, dataId: str(match.data_id) || null, title: str(match.title) || null,
    coordinates: latitude !== null && Math.abs(latitude) <= 90 && longitude !== null && Math.abs(longitude) <= 180
      ? { latitude, longitude } : null,
  };
  return { state: rank === null ? 'matched without position' : 'ranked', rank, evidence, url: safeLink(match.website) };
}

export async function runLocalGrid(input: Input, ctx: Context, request: (url: URL) => Promise<Row>): Promise<Result> {
  const { grid, width } = planGrid(input);
  const calls = width * width;
  const observations: Observation[] = [];
  const country = /^[a-z]{2}$/i.test(ctx.market) ? ctx.market.toLowerCase() : null;
  let attemptedCalls = 0, rankedPoints = 0, matchedPoints = 0, resolvedPoints = 0;
  let stopped = false;
  for (let i = 0; i < calls; i++) {
    const point = pointAt(grid, width, Math.floor(i / width), i % width);
    let reading: Reading = { state: 'not attempted', rank: null, evidence: { reason: 'Collection stopped after a supplier failure.' } };
    if (!stopped) {
      const url = new URL('https://www.searchapi.io/api/v1/search');
      url.search = new URLSearchParams({ engine: 'google_maps', q: grid.keyword, hl: ctx.language, page: '1',
        ll: '@' + point.latitude + ',' + point.longitude + ',' + grid.zoom + 'z' }).toString();
      if (country) url.searchParams.set('gl', country);
      attemptedCalls++;
      try {
        const data = await request(url);
        if (str(obj(data.search_metadata).status).toLowerCase() !== 'success' || data.error) {
          stopped = true;
          reading = { state: 'unknown', rank: null, evidence: { supplierSearchId: str(obj(data.search_metadata).id) || null,
            reason: 'The supplier did not report a successful search.' } };
        } else reading = readPage(data, grid.placeId);
      } catch {
        stopped = true;
        reading = { state: 'unknown', rank: null, evidence: { reason: 'The supplier request did not return usable evidence.' } };
      }
    }
    if (reading.state === 'ranked') rankedPoints++;
    if (reading.state === 'ranked' || reading.state === 'matched without position') matchedPoints++;
    if (reading.state === 'ranked' || reading.state === 'absent on returned page') resolvedPoints++;
    observations.push({ kind: 'local-grid-point', label: grid.keyword + ' · row ' + point.row + ', column ' + point.column,
      value: reading.rank, url: reading.url, details: { ...point, targetPlaceId: grid.placeId, zoom: grid.zoom,
        state: reading.state, ...reading.evidence } });
  }
  const coverage = resolvedPoints === calls ? 'complete' : resolvedPoints || matchedPoints ? 'partial' : 'unavailable';
  return { observations: [{ kind: 'local-grid-coverage', label: 'Local map grid coverage', value: coverage,
    details: { keyword: grid.keyword, targetPlaceId: grid.placeId, gridSize: grid.gridSize, spacingMeters: grid.spacingMeters,
      center: { latitude: grid.latitude, longitude: grid.longitude }, zoom: grid.zoom, country, language: ctx.language,
      resultPage: 1, plannedCalls: calls, attemptedCalls, resolvedPoints, matchedPoints, rankedPoints,
      unknownPositions: calls - resolvedPoints, unattemptedPoints: calls - attemptedCalls } }, ...observations], recommendations: [] };
}
