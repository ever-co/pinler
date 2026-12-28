// SPDX-License-Identifier: Apache-2.0
// The answers of outside services the old browser tests relied on, in the order those tests ask for them.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import test from 'node:test';
import { addressHeader, startStandIn } from './src/server.mjs';

async function withSuppliers(use) {
  const standIn = await startStandIn({ files: [join(import.meta.dirname, 'suppliers')] });
  const ask = async (url, { bearer, form, json } = {}) => {
    const headers = { [addressHeader]: url, ...(bearer && { authorization: 'Bearer ' + bearer }) };
    const body = form ? new URLSearchParams(form).toString() : json && JSON.stringify(json);
    const response = await fetch(standIn.origin, { method: body ? 'POST' : 'GET', headers, body });
    const text = await response.text();
    return { status: response.status, body: text.startsWith('{') ? JSON.parse(text) : text };
  };
  try {
    await use(ask);
  } finally {
    await standIn.close();
  }
}

const tokens = 'https://oauth2.googleapis.com/token';
const consent = (code) => ({ form: { grant_type: 'authorization_code', code } });
const refresh = (token) => ({ form: { grant_type: 'refresh_token', refresh_token: token } });

test('an account gives its visits in two pages, after its list was down once', async () => {
  await withSuppliers(async (ask) => {
    assert.match((await ask(tokens, consent('ga4.wrong-scope.x'))).body.scope, /openid$/);
    const { refresh_token: kept } = (await ask(tokens, consent('ga4.ok.x'))).body;
    const { access_token: bearer } = (await ask(tokens, refresh(kept))).body;
    const accounts = 'https://analyticsadmin.googleapis.com/v1beta/accountSummaries?pageSize=200';
    assert.equal((await ask(accounts, { bearer })).status, 503);
    assert.equal((await ask(accounts, { bearer })).body.nextPageToken, 'second');
    const { body } = await ask(accounts + '&pageToken=second', { bearer });
    assert.deepEqual(body.accountSummaries[0].propertySummaries.map(({ property }) => property), ['properties/101', 'properties/202']);
    const page = (offset) => ({ bearer, json: { limit: '500', offset, dimensionFilter: { filter: { fieldName: 'hostName', stringFilter: { matchType: 'FULL_REGEXP' } } } } });
    const report = 'https://analyticsdata.googleapis.com/v1beta/properties/202:runReport';
    const rows = [(await ask(report, page('0'))).body.rows, (await ask(report, page('500'))).body.rows].flat();
    assert.deepEqual([rows.length, rows.at(-1).dimensionValues[0].value], [501, '/path-501']);
  });
});

test('the searches end with a row of another site, and the consent is gone until it is given again', async () => {
  await withSuppliers(async (ask) => {
    const { refresh_token: first } = (await ask(tokens, consent('gsc.ok.x'))).body;
    const { access_token: bearer } = (await ask(tokens, refresh(first))).body;
    const page = (startRow) => ({ bearer, json: { rowLimit: 500, startRow, dimensionFilterGroups: [{ filters: [{ dimension: 'page', operator: 'includingRegex' }] }] } });
    const query = 'https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Aexample.test/searchAnalytics/query';
    const rows = [(await ask(query, page(0))).body.rows, (await ask(query, page(500))).body.rows].flat();
    assert.deepEqual([rows.length, rows.at(-1).keys[0]], [502, 'outside-project']);
    assert.deepEqual(await ask(tokens, refresh(first)), { status: 400, body: { error: 'invalid_grant' } });
    const { refresh_token: second } = (await ask(tokens, consent('gsc.ok.y'))).body;
    assert.notEqual(second, first);
    assert.equal((await ask(tokens, refresh(second))).status, 200);
  });
});

test('the market index answers only the two questions it was asked', async () => {
  await withSuppliers(async (ask) => {
    const address = 'https://api.dataforseo.com/v3/ai_optimization/llm_mentions/';
    const place = { location_name: 'United States', language_code: 'en' };
    const sources = { ...place, platform: 'google', internal_list_limit: 10, target: [{ keyword: 'inventory forecasting', search_scope: ['question'] }] };
    const { body } = await ask(address + 'target_metrics/live', { json: [sources] });
    assert.equal(body.tasks[0].result[0].aggregated_metrics.sources_domain[0].mentions, 18);
    assert.equal((await ask(address + 'target_metrics/live', { json: [{ ...sources, language_code: 'de' }] })).status, 501);
  });
});

test('two pages of other sites can be read and no others', async () => {
  await withSuppliers(async (ask) => {
    assert.match((await ask('https://reviews.example.org/salon-guides/best-booking-apps')).body, /9 best salon booking apps/);
    assert.match((await ask('https://reviews.example.org/contact')).body, /tips@reviews\.example\.org/);
    assert.equal((await ask('https://reviews.example.org/about')).status, 501);
  });
});
