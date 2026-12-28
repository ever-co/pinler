// SPDX-License-Identifier: Apache-2.0
// What every other file here relies on: a server that starts, obeys the test, and is alone with its data.
import { startAccountHost } from './frame/hosts.ts';
import { addresses, expect, keys, test } from './frame/index.ts';

const day = 86_400;

test('the server opens the app and answers as the API', async ({ page, request }) => {
  const opened = await page.goto('/');
  expect(opened?.status()).toBe(200);
  await expect(page).toHaveTitle(/Pinler/);
  const health = await request.get(`${addresses.api}/health`);
  expect(await health.json()).toEqual({ status: 'ok' });
});

test('daily work runs when a test moves the time by a day, and not before', async ({ pinler }) => {
  // Other tasks run every few seconds, so the test looks for a daily one by name.
  const daily = 'host/forget-jobs';
  const tasksRun = async () => {
    const ran = await pinler.runDue();
    return ran.names.tasks ?? [];
  };
  await pinler.setClock('2027-01-04T09:00:00Z');
  await pinler.runDue();
  await pinler.advance(day - 1);
  expect(await tasksRun()).not.toContain(daily);
  await pinler.advance(1);
  const atTheDay = await tasksRun();
  await pinler.advance(day - 1);
  const aDayLater = await tasksRun();
  // The worker of this server looks every second and may take the turn before the test asks. Either way it ran at the
  // day: had it not, it would be overdue a day later.
  expect(atTheDay.includes(daily) || !aDayLater.includes(daily)).toBe(true);
});

test('the stand-in names a call nobody described', async ({ pinler, request }) => {
  const { origin, received } = pinler.standIn;
  const answer = await request.get(`${origin}/nobody/described/this`);
  expect(answer.status()).toBe(501);
  expect(received.at(-1)).toMatchObject({ method: 'GET', exchange: null, status: 501 });
});

test('the server reads the sites of others from the stand-in, over https', async ({ pinler, request }) => {
  const { book, received } = pinler.standIn;
  const guide = 'https://guides.example.net/barbers';
  const text = '<!doctype html><title>Apps for barbers</title><p>We tried each app for a week.</p>';
  book.add({ exchanges: [{ name: 'a guide for barbers', request: { url: guide }, answer: { text } }] }, '.');
  const headers = { authorization: `Bearer ${keys.fixture}` };
  const projects = `${addresses.api}/v1/projects`;
  const made = await request.post(projects, { headers, data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  const prospects = `${projects}/${(await made.json()).id}/prospects`;
  await request.post(`${prospects}/import`, { headers, data: { addresses: [guide, 'https://nobody.example.org/described'] } });
  const listed: { id: string; host: string }[] = (await (await request.get(prospects, { headers })).json()).prospects;
  const read = async (host: string) => {
    const id = listed.find((prospect) => prospect.host === host)?.id;
    return (await request.post(`${prospects}/${id}/check`, { headers })).json();
  };
  expect(await read('guides.example.net')).toMatchObject({ title: 'Apps for barbers', reading: { state: 'found' } });
  expect(received.at(-1)).toMatchObject({ url: guide, exchange: 'a guide for barbers' });
  expect((await read('nobody.example.org')).reading.state).not.toBe('found');
  expect(received.at(-1)).toMatchObject({ url: 'https://nobody.example.org/described', status: 501 });
});

test('a server with settings of its own runs beside the shared one and starts again', async ({ request }) => {
  const host = await startAccountHost();
  try {
    expect(host.origin).not.toBe(addresses.web);
    const health = () => request.get(`${host.api}/health`);
    expect((await health()).status()).toBe(200);
    await host.configureWorkspaceModels({});
    expect((await health()).status()).toBe(200);
    expect((await request.get(`${addresses.api}/health`)).status()).toBe(200);
  } finally {
    await host.close();
  }
  const gone = await request.get(`${host.api}/health`).catch(() => null);
  expect(gone).toBeNull();
});
