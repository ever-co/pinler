// SPDX-License-Identifier: Apache-2.0
import type { Page } from '@playwright/test';
import type { ConnectionsProvider, DestinationRecommendation, ResearchPrice, Run } from '@ever-pinler/runtime-api-client/api';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const submissions = '/projects/harbor-cafe/submissions';

test('a project without a product profile is asked for one first, and the destinations follow once it is saved', async ({ page, openAs }) => {
  await openAs('account', '/projects/green-bikes/submissions');
  await expect(page.getByText('Describe the product once. Every entry Pinler prepares for a list or directory is built from this profile.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Where to list it' })).toHaveCount(0);
  await noSeriousFinding(page);

  await page.getByLabel('Product name').fill('Green Routes');
  await page.getByLabel('Kind').selectOption('Web app');
  await page.getByLabel('One-line summary').fill('Plan bike routes that stay on quiet streets.');
  await page.getByLabel('Description').fill('Green Routes plans bike routes on quiet streets and shares them with a link.');
  await page.getByLabel(/^Categories/).fill('bikes, cycling, maps, routes, streets, commuting, travel, planning, sharing, cities, outdoors, safety, parks, weather');
  await page.getByLabel(/^GitHub repository/).fill('https://github.com/green-example/green-routes');
  await page.getByRole('button', { name: 'Save profile' }).click();

  await expect(page.getByRole('heading', { name: 'Where to list it' })).toBeVisible();
  await expect(page.getByText('Nothing prepared yet')).toBeVisible();
  await page.getByRole('link', { name: 'Product profile' }).click();
  await expect(page.getByRole('heading', { name: 'Green Routes' })).toBeVisible();
  const kept = page.getByText(/^Web app · Revision 1/);
  await expect(kept).toContainText('outdoors, safety');
  await expect(kept).not.toContainText('parks');
  await expect(page.getByText("Read the repository so Pinler can check each list's star, age and licence rules.")).toBeVisible();
});

test('the progress, the destinations that fit and every entry show, and a destination is prepared, approved and recorded', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const band = page.getByLabel('Submission progress');
  await expect(band.getByText('Prepared')).toBeVisible();
  await expect(band.getByText('Listed')).toBeVisible();
  await expect(page.getByText('Now: 30 referring domains, read Dec 6, 2026.')).toBeVisible();
  await expect(page.getByText('18 more referring domains than before.')).toBeVisible();
  const readiness = page.getByRole('region', { name: 'Before the first submission' });
  await expect(readiness.getByText('Ready', { exact: true })).toBeVisible();
  const privacy = readiness.getByRole('listitem').filter({ hasText: 'Privacy policy' });
  await expect(privacy.getByRole('link')).toHaveAttribute('href', /\/privacy$/);
  const terms = readiness.getByRole('listitem').filter({ hasText: 'Terms of use' });
  await expect(terms.getByText('optional, not found')).toBeVisible();
  await expect(terms.getByText('Some directories ask for terms of use. Link them from the home page if you have them.')).toBeVisible();
  await expect(page.getByText('5 destinations fit this product')).toBeVisible();
  const weekly = page.locator('article').filter({ has: page.getByRole('heading', { name: 'Cafe Tech Weekly' }) });
  await expect(weekly.getByText('Needs a repository at least two years old.')).toBeVisible();
  await expect(weekly.getByText('Qualifies from Mar 14, 2027.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open draft' })).toBeVisible();
  await expect(page.getByText('menus.example.com, cited 4 times')).toBeVisible();
  await expect(page.getByRole('listitem').filter({ hasText: 'menus.example.com' }).getByText('new this week')).toBeVisible();
  await expect(page.getByRole('listitem').filter({ hasText: 'cafe-guide.example.com' }).getByText('new this week')).toHaveCount(0);
  await expect(page.getByText(/^Pinler looks for new sites and lists every week\. Next look: /)).toBeVisible();
  await expect(page.getByRole('link', { name: 'Write its playbook in the catalog on GitHub' })).toHaveAttribute('href', /\/pinler-catalog\/tree\/develop\/destinations#proposing-a-change$/);
  await expect(page.getByText('linked from Awesome Menus')).toBeVisible();
  const tracker = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Submissions', level: 2 }) });
  await expect(tracker.getByRole('heading', { name: 'Cafe Launches' })).toBeVisible();
  await expect(page.locator('#submission-cafe-launches')).toContainText('listed');
  await expect(tracker.getByText('declined')).toBeVisible();
  await noSeriousFinding(page);

  const shelf = page.locator('article').filter({ has: page.getByRole('heading', { name: 'API Shelf' }) });
  await shelf.getByRole('button', { name: 'Prepare entry' }).click();
  await expect(page.getByRole('heading', { name: 'Entry for API Shelf' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open the submission form' })).toHaveAttribute('href', 'https://api-shelf.example.com/submit');
  await expect(page.getByText('Approving records this exact version. A later change to the entry or to the list needs a new approval.')).toBeVisible();
  await page.getByRole('button', { name: 'Approve this entry' }).click();
  await expect(page.getByRole('heading', { name: 'Send it' })).toBeVisible();
  await expect(page.getByText(/^Fill in the form from this entry, or ask your coding agent/)).toBeVisible();
  await noSeriousFinding(page);
  await page.getByLabel('Listing or confirmation address').fill('https://forms.example.org/thanks/harbor-menu');
  await page.getByRole('button', { name: 'Record it' }).click();
  await expect(page.getByRole('link', { name: 'Confirmation page' })).toBeVisible();
  await expect(page.getByText(/Once the destination shows your product, record its listing page and Pinler follows it\.$/)).toBeVisible();
  await expect(page.getByLabel('Listing page address')).toBeVisible();
});

// A made-up form of a directory: the bookmark fills the fields about the product and leaves the person's own to them.
const directoryForm = `
  <form>
    <label>Tool name <input name="tool"></label>
    <label>Website <input type="url" name="link"></label>
    <label>Short description <input name="pitch"></label>
    <label>Description <textarea name="about"></textarea></label>
    <label>Your email <input type="email" name="email"></label>
    <label>Your name <input name="contact"></label>
    <button type="submit">Submit</button>
  </form>`;

test('an approved web form entry waits for the person, and its bookmark fills the form without sending it', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const turn = page.getByRole('region', { name: 'Your turn' });
  await expect(turn.getByText(/^Pinler never sends a web form\./)).toBeVisible();
  const tools = turn.getByRole('listitem').filter({ hasText: 'Menu Tools' });
  await expect(tools.getByRole('link', { name: 'Open the submission form' })).toHaveAttribute('href', 'https://menu-tools.example.com/submit');
  await noSeriousFinding(page);
  await tools.getByRole('link', { name: 'Review' }).click();

  await expect(page.getByRole('heading', { name: 'Entry for Menu Tools' })).toBeVisible();
  await expect(page.getByText(/^Drag this link to the bookmarks bar of your browser, open the form of Menu Tools/)).toBeVisible();
  const bookmark = page.getByRole('link', { name: 'Fill the form of Menu Tools' });
  await bookmark.click();
  await expect(page.getByRole('heading', { name: 'Entry for Menu Tools' })).toBeVisible();
  await noSeriousFinding(page);
  const address = (await bookmark.getAttribute('href')) ?? '';
  expect(address.startsWith('javascript:')).toBe(true);

  await page.goto('about:blank');
  await page.setContent(directoryForm);
  const sent: string[] = [];
  page.on('request', (request) => sent.push(request.url()));
  await page.evaluate(decodeURIComponent(address.slice('javascript:'.length)));
  await expect(page.getByLabel('Tool name')).toHaveValue('Harbor Menu');
  await expect(page.getByLabel('Website')).toHaveValue('https://harbor-cafe.example.com');
  await expect(page.getByLabel('Short description')).toHaveValue('Read the menu and opening hours of a cafe from any app.');
  await expect(page.getByLabel('Description', { exact: true })).toHaveValue(/^Harbor Menu serves the menu, prices and opening hours of a cafe as JSON/);
  await expect(page.getByLabel('Your email')).toHaveValue('');
  await expect(page.getByLabel('Your name')).toHaveValue('');
  await expect(page.getByRole('status')).toHaveText('Pinler filled 4 fields. Check each one, then send the form yourself.');
  expect(sent).toEqual([]);
});

test('an entry says what its destination asks and gives before it goes out', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const turn = page.getByRole('region', { name: 'Your turn' });
  await turn.getByRole('listitem').filter({ hasText: 'Menu Tools' }).getByRole('link', { name: 'Review' }).click();
  await expect(page.getByRole('heading', { name: 'What Menu Tools asks and gives' })).toBeVisible();
  const said = (label: string) => page.getByRole('term').filter({ hasText: label }).locator('xpath=following-sibling::dd').getByRole('paragraph');
  await expect(said('Cost')).toHaveText(['Free with their badge, a link search engines follow', /^Fast lane, \$19 once$/]);
  await expect(said('Run by')).toHaveText('Harbor Listings');
  await expect(said('Account')).toHaveText('The form opens after you sign in with Google or GitHub');
  await expect(said('Form')).toHaveText(['On another site, forms.example.net', 'A bot check guards it, so a person sends it']);
  await expect(said('Link back')).toHaveText(['The free way in needs its badge on your home page', 'It looks for it after 7 days']);
  await expect(said('Your link')).toHaveText('Search engines follow it on a condition the site sets');
  await expect(page.getByRole('term').filter({ hasText: 'Launch day' })).toHaveCount(0);
  await noSeriousFinding(page);
});

test('the plan a person picks stays with the entry, and a paid one needs no badge of the free way in', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const turn = page.getByRole('region', { name: 'Your turn' });
  await turn.getByRole('listitem').filter({ hasText: 'Menu Tools' }).getByRole('link', { name: 'Review' }).click();
  const plan = page.getByLabel('Your plan');
  await expect(plan.getByRole('option')).toHaveText([
    'Not picked yet',
    'Free with their badge, a link search engines follow',
    'Fast lane, $19 once',
  ]);
  await expect(plan).toHaveValue('');
  const badge = page.getByRole('heading', { name: 'The link back to Menu Tools' });
  await expect(badge).toBeVisible();
  await plan.selectOption('Fast lane');
  await expect(page.getByText('You buy it yourself on the site of Menu Tools. Pinler pays for nothing.')).toBeVisible();
  await expect(badge).toHaveCount(0);
  await page.reload();
  await expect(plan).toHaveValue('Fast lane');
  await noSeriousFinding(page);
  await plan.selectOption('Not picked yet');
  await expect(badge).toBeVisible();
});

test('the page that carries the badge is read when asked, and says since when it links back', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const turn = page.getByRole('region', { name: 'Your turn' });
  await turn.getByRole('listitem').filter({ hasText: 'Menu Tools' }).getByRole('link', { name: 'Review' }).click();
  await expect(page.getByRole('heading', { name: 'The link back to Menu Tools' })).toBeVisible();
  const address = page.getByLabel('Page that carries it');
  await expect(address).toHaveValue('https://harbor-cafe.example.com');
  await page.getByRole('button', { name: 'Read my page' }).click();
  const said = page.getByRole('status').filter({ hasText: 'Menu Tools' });
  await expect(said).toContainText('https://harbor-cafe.example.com has had no link to Menu Tools since');
  await address.fill('https://menu-tools.example.com/badge');
  await page.getByRole('button', { name: 'Read my page' }).click();
  await expect(page.getByText("Give a page of the product's own website, with https.")).toBeVisible();
  await address.fill('https://harbor-cafe.example.com/partners');
  await page.getByRole('button', { name: 'Read my page' }).click();
  await expect(said).toContainText('https://harbor-cafe.example.com/partners has linked to Menu Tools since');
  await noSeriousFinding(page);
});

test('a page that linked back and cannot be read now is said to be unread, and what was known stays', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const turn = page.getByRole('region', { name: 'Your turn' });
  await turn.getByRole('listitem').filter({ hasText: 'Menu Tools' }).getByRole('link', { name: 'Review' }).click();
  const address = page.getByLabel('Page that carries it');
  const read = page.getByRole('button', { name: 'Read my page' });
  await address.fill('https://harbor-cafe.example.com/partners');
  await read.click();
  const known = page.getByText('https://harbor-cafe.example.com/partners has linked to Menu Tools since');
  await expect(known).toBeVisible();
  const unread = page.getByText('https://harbor-cafe.example.com/partners could not be read just now. What Pinler knew before stays.');
  await expect(unread).toHaveCount(0);
  await read.click();
  await expect(unread).toBeVisible();
  await expect(known).toBeVisible();
  await noSeriousFinding(page);

  await address.fill('https://harbor-cafe.example.com');
  await read.click();
  await expect(page.getByText('https://harbor-cafe.example.com has had no link to Menu Tools since')).toBeVisible();
  await expect(unread).toHaveCount(0);
});

test('a web form entry shows the words for each field it publishes and takes a description of its own', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const shelf = page.locator('article').filter({ has: page.getByRole('heading', { name: 'API Shelf' }) });
  await shelf.getByRole('button', { name: 'Prepare entry' }).click();
  await expect(page.getByRole('heading', { name: 'Entry for API Shelf' })).toBeVisible();
  const fields = page.getByRole('list').filter({ hasText: 'Tagline' });
  const tagline = fields.getByRole('listitem').filter({ hasText: 'Tagline' });
  await expect(tagline.getByText(/^55 of 60 characters$/)).toBeVisible();
  await expect(tagline.getByText('Read the menu and opening hours of a cafe from any app.')).toBeVisible();
  await expect(tagline.getByRole('button', { name: 'Copy' })).toBeVisible();
  const story = fields.getByRole('listitem').filter({ hasText: 'Story' });
  await expect(story.getByText(/^At least 50 characters$/)).toBeVisible();
  await expect(story.getByText('You write this one on the form.')).toBeVisible();
  await noSeriousFinding(page);

  await page.getByText('Write a description for this destination').click();
  const written = page.getByRole('textbox', { name: 'Write a description for this destination' });
  await written.fill('Harbor Menu keeps the menu, the prices and the opening hours of every cafe in one place, and any app reads them as JSON the moment the counter changes them, all day long.');
  await page.getByRole('button', { name: 'Use this description' }).click();
  await expect(page.getByRole('alert')).toContainText(/This form takes a description up to 160 characters\./);
  await expect(page.getByRole('button', { name: 'Approve this entry' })).toHaveCount(0);
  await written.fill('Harbor Menu gives any app the menu, prices and opening hours of a cafe.');
  await page.getByRole('button', { name: 'Use this description' }).click();
  const description = fields.getByRole('listitem').filter({ hasText: 'Description' });
  await expect(description.getByText('Harbor Menu gives any app the menu, prices and opening hours of a cafe.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Approve this entry' })).toBeVisible();
  await page.getByRole('button', { name: 'Return to the profile description' }).click();
  await expect(description.getByText(/^Harbor Menu serves the menu, prices and opening hours of a cafe as JSON/)).toBeVisible();
});

test('what a person typed in one form of an entry stays when another change reads the entry again', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const shelf = page.locator('article').filter({ has: page.getByRole('heading', { name: 'API Shelf' }) });
  await shelf.getByRole('button', { name: 'Prepare entry' }).click();
  await expect(page.getByRole('heading', { name: 'Entry for API Shelf' })).toBeVisible();
  await page.getByText('Write a description for this destination').click();
  const written = page.getByRole('textbox', { name: 'Write a description for this destination' });
  const long = 'Harbor Menu keeps the menu, the prices and the opening hours of every cafe in one place, and any app reads them as JSON the moment the counter changes them, all day long.';
  await written.fill(long);

  await page.getByText('Write a summary for this destination').click();
  await page.getByRole('textbox', { name: 'Write a summary for this destination' }).fill('Menus of cafes for any app.');
  await page.getByRole('button', { name: 'Use this summary' }).click();
  await expect(page.getByRole('button', { name: 'Return to the generated entry' })).toBeVisible();
  await expect(written).toHaveValue(long);
  await page.getByRole('button', { name: 'Use this description' }).click();
  await expect(page.getByRole('alert')).toContainText(/This form takes a description up to 160 characters\./);
});

/** A supplier that measures sites, with the runs it was asked for. A run is under way at its first read, then done. */
async function measuringSupplier(page: Page, answerOf: (call: number) => 'given' | 'lost' = () => 'given') {
  const asked: { capability: string; target: unknown }[] = [];
  const kept = new Map<string, string>();
  let calls = 0;
  const reads = new Map<string, number>();
  const supplier: Partial<ConnectionsProvider> = { id: 'made-up-links', name: 'Made-up links', kind: 'research', configured: true };
  await page.route('**/api/v1/providers', (route) => route.fulfill({ json: [{ ...supplier, capabilities: ['backlinks', 'domain'] }] }));
  await page.route('**/api/v1/projects/*/runs/price', (route) => {
    const { capability } = route.request().postDataJSON();
    const price: Partial<ResearchPrice> = { capability, meteredRuns: 1, plannedCalls: 1, mostUsd: 0.02, cost: null };
    return route.fulfill({ json: price });
  });
  const answered = (id: string, status: Run['status']): Partial<Run> => {
    const isVisits = id.endsWith('domain');
    if (status !== 'completed') return { id, capability: isVisits ? 'domain' : 'backlinks', status, error: null };
    // The second reading fails, so its reason has to reach the person.
    return isVisits
      ? { id, capability: 'domain', status: 'failed', error: 'The supplier has no figures for this site.' }
      : { id, capability: 'backlinks', status, error: null };
  };
  await page.route('**/api/v1/projects/*/runs', (route) => {
    const { capability, input } = route.request().postDataJSON();
    // As the server does: a key it has seen gives back the run it started then.
    const key = route.request().headers()['idempotency-key'] ?? '';
    let id = kept.get(key);
    if (!id) {
      asked.push({ capability, target: input.target });
      id = `run-${asked.length}-${capability}`;
      kept.set(key, id);
    }
    calls += 1;
    if (answerOf(calls) === 'lost') return route.abort('connectionreset');
    return route.fulfill({ status: 202, json: answered(id, 'queued') });
  });
  await page.route('**/api/v1/projects/*/runs/run-*', (route) => {
    const id = new URL(route.request().url()).pathname.split('/').at(-1) ?? '';
    const read = (reads.get(id) ?? 0) + 1;
    reads.set(id, read);
    return route.fulfill({ json: answered(id, read === 1 ? 'running' : 'completed') });
  });
  return asked;
}

test('what measuring a site costs is said before anything runs', async ({ page, openAs }) => {
  const asked = await measuringSupplier(page);
  await openAs('account', submissions);
  const own = page.getByRole('group', { name: 'Product site' });
  await own.getByRole('button', { name: 'Measure again: harbor-cafe.example.com' }).click();
  const price = page.getByRole('group', { name: 'What measuring harbor-cafe.example.com costs' });
  await expect(price).toContainText('starts two metered runs with Made-up links');
  await expect(price).toContainText('Both cost at most $0.04.');
  await noSeriousFinding(page);
  await price.getByRole('button', { name: 'Cancel' }).click();
  await expect(price).toHaveCount(0);
  expect(asked).toEqual([]);
});

test('a site is measured with two runs, and what could not be read says why', async ({ page, openAs }) => {
  const asked = await measuringSupplier(page);
  // One directory of the ranking has a site of its own, which nobody measured yet.
  await page.route('**/destination-recommendations?*', async (route) => {
    const response = await route.fetch();
    const found: DestinationRecommendation[] = await response.json();
    const site = { site: 'cafe-tech-weekly.example.com', referringDomains: null, monthlyVisits: null };
    await route.fulfill({ json: found.map((one) => (one.destination.name === 'Cafe Tech Weekly' ? { ...one, siteMetrics: site } : one)) });
  });
  await openAs('account', submissions);
  await page.getByRole('button', { name: 'Measure cafe-tech-weekly.example.com' }).click();
  const start = page.getByRole('button', { name: 'Start both runs' });
  await start.click();
  await expect(page.getByRole('status').filter({ hasText: 'Measuring cafe-tech-weekly.example.com. The figures appear here when both runs finish.' })).toBeVisible();
  await expect(page.getByText('The visits a month could not be read: The supplier has no figures for this site.')).toBeVisible({ timeout: 15_000 });
  await expect(page.getByRole('button', { name: 'Measure cafe-tech-weekly.example.com' })).toBeVisible();
  const target = 'cafe-tech-weekly.example.com';
  expect(asked).toEqual([
    { capability: 'backlinks', target },
    { capability: 'domain', target },
  ]);
});

/** Reads the price of the product's own site and starts both runs, of which the second call is not answered as it should. */
async function startsWithOneFailure(page: Page) {
  const own = page.getByRole('group', { name: 'Product site' });
  await own.getByRole('button', { name: 'Measure again: harbor-cafe.example.com' }).click();
  const start = own.getByRole('button', { name: 'Start both runs' });
  await start.click();
  await expect(own.getByRole('alert')).toBeVisible();
  await expect(start).toBeEnabled();
  return { own, start };
}

const ownSiteRuns = ['backlinks', 'domain'].map((capability) => ({ capability, target: 'harbor-cafe.example.com' }));

test('starting again after one of the two runs failed to start pays for no run twice', async ({ page, openAs }) => {
  const asked = await measuringSupplier(page);
  let refusals = 0;
  await page.route('**/api/v1/projects/*/runs', (route) => {
    const isVisits = route.request().postDataJSON().capability === 'domain';
    if (!isVisits || refusals > 0) return route.fallback();
    refusals += 1;
    return route.fulfill({ status: 503, json: { statusCode: 503, message: 'The supplier did not answer.' } });
  });
  await openAs('account', submissions);
  const { own, start } = await startsWithOneFailure(page);
  expect(asked).toEqual(ownSiteRuns.slice(0, 1));
  await start.click();
  await expect(own.getByRole('status').filter({ hasText: 'Measuring harbor-cafe.example.com. The figures appear here when both runs finish.' })).toBeVisible();
  await expect(own.getByRole('alert')).toHaveCount(0);
  expect(asked).toEqual(ownSiteRuns);
});

test('starting again after an answer got lost gives the same two runs, and a new price starts new ones', async ({ page, openAs }) => {
  const asked = await measuringSupplier(page, (call) => (call === 2 ? 'lost' : 'given'));
  await openAs('account', submissions);
  const { own, start } = await startsWithOneFailure(page);
  await start.click();
  await expect(own.getByText('The visits a month could not be read: The supplier has no figures for this site.')).toBeVisible({ timeout: 15_000 });
  expect(asked).toEqual(ownSiteRuns);
  await own.getByRole('button', { name: 'Measure again: harbor-cafe.example.com' }).click();
  await start.click();
  await expect(own.getByRole('status').filter({ hasText: 'Measuring harbor-cafe.example.com. The figures appear here when both runs finish.' })).toBeVisible();
  expect(asked).toEqual([...ownSiteRuns, ...ownSiteRuns]);
});

test('a list entry shows its line in the file, takes a section and a rewrite, and tells the agent how to send it once approved', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const awesome = page.locator('article').filter({ has: page.getByRole('heading', { name: 'Awesome Menus', level: 3 }) }).last();
  await awesome.getByRole('link', { name: 'Review' }).click();
  await expect(page.getByRole('heading', { name: 'Entry for Awesome Menus' })).toBeVisible();
  await expect(page.getByText('Pinler searched Awesome Menus and found no listing for this product.')).toBeVisible();
  await expect(page.getByText('menu-lists/awesome-menus · README.md · line 14')).toBeVisible();
  await expect(page.getByText('+ - [Harbor Menu](https://github.com/harbor-example/harbor-menu) - Read the menu and opening hours of a cafe from any app.')).toBeVisible();
  await expect(page.getByRole('link', { name: "Read the destination's rules" })).toBeVisible();
  await page.getByLabel('Section of the list').selectOption('Apps');
  await expect(page.getByLabel('Section of the list')).toHaveValue('Apps');

  await page.getByText('Rewrite the entry').click();
  await page.getByRole('textbox', { name: 'Rewrite the entry' }).fill('Cafe menus and hours as JSON.');
  await page.getByRole('button', { name: 'Use this entry' }).click();
  await expect(page.getByText('+ - [Harbor Menu](https://github.com/harbor-example/harbor-menu) - Cafe menus and hours as JSON.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Return to the generated entry' })).toBeVisible();
  await noSeriousFinding(page);

  await page.getByRole('button', { name: 'Approve this entry' }).click();
  await expect(page.getByText(/^Ask your coding agent to send this entry\. It reads it with get_submission_handoff,/)).toBeVisible();
  await expect(page.getByRole('link', { name: 'Send it yourself on GitHub' })).toBeVisible();
  await expect(page.getByLabel('Pull request address')).toBeVisible();
});

test('a cited site and a list are proposed once, stay in the workspace and can be removed', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const form = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Propose a destination', level: 2 }) });
  const added = form.getByRole('listitem').filter({ hasText: 'cafe-launches.example.com' });
  await expect(added.getByText('In the catalog now, as Cafe Launches.')).toBeVisible();

  await page.getByRole('button', { name: 'Propose menus.example.com' }).click();
  const address = form.getByLabel('Address of the site or the list');
  await expect(address).toBeFocused();
  await expect(address).toHaveValue('https://menus.example.com');
  await form.getByLabel('What it takes').fill('Menus of cafes.');
  await form.getByLabel('Page with its rules').fill('https://menus.example.com/rules');
  await form.getByRole('button', { name: 'Keep the proposal' }).click();
  const kept = form.getByRole('listitem').filter({ hasText: 'menus.example.com' });
  await expect(kept.getByText('Menus of cafes.')).toBeVisible();
  await expect(kept.getByRole('link', { name: 'Its rules' })).toHaveAttribute('href', 'https://menus.example.com/rules');
  await expect(address).toHaveValue('');
  const cited = page.getByRole('listitem').filter({ hasText: 'menus.example.com, cited 4 times' });
  await expect(cited.getByText('proposed', { exact: true })).toBeVisible();
  await noSeriousFinding(page);

  await address.fill('https://github.com/menu-lists/awesome-menus');
  await form.getByRole('button', { name: 'Keep the proposal' }).click();
  await expect(form.getByRole('alert')).toHaveText('The catalog has Awesome Menus already.');
  await expect(address).toHaveValue('https://github.com/menu-lists/awesome-menus');

  await form.getByRole('button', { name: 'Remove the proposal of menus.example.com' }).click();
  await expect(kept).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Propose menus.example.com' })).toBeVisible();
});

test('a connected model writes the entry, which is kept only once the person uses it', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const awesome = page.locator('article').filter({ has: page.getByRole('heading', { name: 'Awesome Menus', level: 3 }) }).last();
  await awesome.getByRole('link', { name: 'Review' }).click();
  await page.getByText('Rewrite the entry').click();
  await page.getByRole('button', { name: 'Write it with Made-up writer' }).click();
  await expect(page.getByText('Made-up writer wrote this from your product profile, 43 of 120 characters. Read it before you use it.')).toBeVisible();
  const field = page.getByRole('textbox', { name: 'Rewrite the entry' });
  await expect(field).toHaveValue('[Harbor Menu](https://github.com/harbor-example/harbor-menu) - Serve the menu and hours of a cafe as JSON.');
  await expect(page.getByRole('button', { name: 'Return to the generated entry' })).toHaveCount(0);
  await noSeriousFinding(page);
  await page.getByRole('button', { name: 'Use this entry' }).click();
  await expect(page.getByRole('button', { name: 'Return to the generated entry' })).toBeVisible();
});

test('without a writing model the entry says where to connect one, and with two the person chooses', async ({ page, openAs }) => {
  const model = { kind: 'writing', enabled: true, capabilities: [], credentialFields: [], operations: {}, summary: '' };
  let connected = false;
  await page.route('**/api/v1/providers', (route) => {
    const both = [
      { ...model, id: 'first-writer', name: 'First writer', configured: connected },
      { ...model, id: 'second-writer', name: 'Second writer', configured: connected },
    ];
    return route.fulfill({ json: both });
  });
  await openAs('account', `${submissions}/entries/awesome-menus`);
  await page.getByText('Rewrite the entry').click();
  await expect(page.getByRole('link', { name: 'connect one' })).toHaveAttribute('href', '/providers');
  connected = true;
  await page.reload();
  await page.getByText('Rewrite the entry').click();
  await page.getByLabel('Writing model').selectOption('Second writer');
  const asked = page.waitForRequest('**/summary-suggestion');
  await page.getByRole('button', { name: 'Write it with Second writer' }).click();
  expect((await asked).postDataJSON()).toEqual({ writerId: 'second-writer' });
});

test('an owner connects GitHub from an approved list entry, sends the entry from that account and forgets it again', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const awesome = page.locator('article').filter({ has: page.getByRole('heading', { name: 'Awesome Menus', level: 3 }) }).last();
  await awesome.getByRole('link', { name: 'Review' }).click();
  await page.getByRole('button', { name: 'Approve this entry' }).click();
  await expect(page.getByText('This list lets Pinler open the pull request for you. Connect a GitHub account to send it from here.')).toBeVisible();
  await page.getByRole('link', { name: 'Connect a GitHub account' }).click();

  await expect(page).toHaveURL(/\/providers#provider-github$/);
  const row = page.locator('#provider-github');
  await expect(row).toBeFocused();
  await expect(row.getByRole('heading', { name: 'GitHub', level: 3 })).toBeVisible();
  await expect(row.getByText('setup required')).toBeVisible();
  const tokenPage = 'https://github.com/settings/tokens/new?scopes=public_repo&description=Ever%20Pinler';
  await expect(row.getByRole('link', { name: 'Create a classic token' })).toHaveAttribute('href', tokenPage);
  const token = row.getByLabel('Classic token');
  await token.fill('not a token');
  await row.getByRole('button', { name: 'Connect GitHub' }).click();
  await expect(row.getByRole('alert')).toHaveText('Paste the token exactly as GitHub shows it.');
  await expect(token).toHaveValue('');
  await token.fill('made_up_token_for_the_stand_in');
  await row.getByRole('button', { name: 'Connect GitHub' }).click();
  await expect(row.getByText(/^Connected as harbor-bot since .+\. Pinler acts with this account only for entries you approve\.$/)).toBeVisible();
  await expect(row.getByText('ready', { exact: true })).toBeVisible();
  await noSeriousFinding(page);

  await page.goBack();
  await expect(page.getByText(/^Pinler forks the list with @harbor-bot, adds this exact entry on a branch of its own/)).toBeVisible();
  await page.getByRole('button', { name: 'Send from @harbor-bot' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Sending. Pinler is opening the pull request with the connected GitHub account' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Pull request #7' })).toBeVisible();

  await page.goto('/providers');
  await row.getByText('Manage GitHub').click();
  await row.getByRole('button', { name: 'Disconnect GitHub' }).click();
  await expect(row.getByText('Forget this GitHub account? Entries already sent stay open on GitHub.')).toBeVisible();
  await row.getByRole('button', { name: 'Confirm disconnect' }).click();
  await expect(row.getByText('setup required')).toBeVisible();
  await expect(row.getByRole('button', { name: 'Connect GitHub' })).toBeVisible();
});

test('while sending through GitHub is off, an approved entry says why and still goes out by hand', async ({ page, openAs }) => {
  await openAs('sending-off', submissions);
  const awesome = page.locator('article').filter({ has: page.getByRole('heading', { name: 'Awesome Menus', level: 3 }) }).last();
  await awesome.getByRole('link', { name: 'Review' }).click();
  await page.getByRole('button', { name: 'Approve this entry' }).click();
  await expect(page.getByText('Sending through GitHub is switched off for this workspace. Send this entry from your agent or by hand.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Connect a GitHub account' })).toHaveCount(0);
  const byHand = page.getByRole('link', { name: 'Send it yourself on GitHub' });
  await expect(byHand).toHaveAttribute('href', 'https://github.com/menu-lists/awesome-menus/edit/main/README.md');
  await page.getByLabel('Pull request address').fill('https://github.com/menu-lists/awesome-menus/pull/7');
  await page.getByRole('button', { name: 'Record it' }).click();
  await expect(page.getByRole('link', { name: 'Pull request #7' })).toBeVisible();
  await noSeriousFinding(page);
});

test('without a key to seal it with, the GitHub row says who can fix that and keeps its form off', async ({ page, openAs }) => {
  await openAs('no-sealing-key', '/providers#provider-github');
  const row = page.locator('#provider-github');
  await expect(row.getByText('An administrator must configure encrypted credential storage before you can connect GitHub.')).toBeVisible();
  await expect(row.getByLabel('Classic token')).toBeDisabled();
  await expect(row.getByRole('button', { name: 'Connect GitHub' })).toBeDisabled();
});

test('a listed entry says what its page links to, and a declined one offers other destinations', async ({ page, openAs }) => {
  await openAs('account', `${submissions}/entries/cafe-launches`);
  await expect(page.getByText(/^Listed: Listing page\. Pinler checks the page every few hours/)).toBeVisible();
  await expect(page.getByText('The listing links to your product, marked nofollow, so search engines may not count it.')).toBeVisible();
  await page.getByRole('button', { name: 'Check now' }).click();
  await expect(page.getByText(/^Last checked /)).toBeVisible();
  await noSeriousFinding(page);

  await page.goto(`${submissions}/entries/public-food-apis`);
  await expect(page.getByText('Closed without being accepted: Issue #42. This destination can be prepared again.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Issue #42' })).toHaveAttribute('href', 'https://github.com/food-apis/public-food-apis/issues/42');
  await expect(page.getByRole('heading', { name: 'Try instead' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'API Shelf' })).toBeVisible();
  await noSeriousFinding(page);
});

test('a long ranking and a long campaign show their first eight until the person asks for all', async ({ page, openAs }) => {
  const twelve = Array.from({ length: 12 }, (_, index) => `Example List ${index + 1}`);
  const id = (name: string) => `github:example-org/${name.toLowerCase().replaceAll(' ', '-')}`;
  await page.route(/\/destination-recommendations\?/, async (route) => {
    const answer = await route.fetch();
    const [first] = await answer.json();
    const items = twelve.map((name) => ({ ...first, submission: null, destination: { ...first.destination, id: id(name), name } }));
    await route.fulfill({ response: answer, json: items });
  });
  await page.route(/\/submission-campaign$/, async (route) => {
    const answer = await route.fetch();
    const view = await answer.json();
    const [first] = view.targets;
    const targets = first ? twelve.map((name) => ({ ...first, destinationId: id(name), destination: { ...first.destination, id: id(name), name } })) : [];
    await route.fulfill({ response: answer, json: { ...view, targets } });
  });
  await openAs('account', submissions);
  const ranking = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Where to list it' }) });
  await expect(ranking.getByText('12 destinations fit this product')).toBeVisible();
  await expect(ranking.getByRole('heading', { level: 3 })).toHaveCount(8);
  await ranking.getByRole('button', { name: 'Show all 12' }).click();
  await expect(ranking.getByRole('heading', { level: 3 })).toHaveCount(12);
  await ranking.getByRole('button', { name: 'Show the top 8' }).click();
  await expect(ranking.getByRole('heading', { level: 3 })).toHaveCount(8);

  const campaign = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Submission plan', level: 2 }) });
  await campaign.getByRole('button', { name: 'Make a submission plan' }).click();
  await campaign.getByRole('button', { name: 'Propose targets' }).click();
  await expect(campaign.getByRole('listitem').filter({ hasText: 'Example List' })).toHaveCount(8);
  await campaign.getByRole('button', { name: 'Show all 12' }).click();
  await expect(campaign.getByRole('listitem').filter({ hasText: 'Example List' })).toHaveCount(12);
  await expect(campaign.getByRole('button', { name: 'Show the first 8' })).toBeVisible();
});

test('the ranking counts and shows every destination that fits, however many answers that takes', async ({ page, openAs }) => {
  const asked: string[] = [];
  await page.route(/\/destination-recommendations\?/, async (route) => {
    const { searchParams } = new URL(route.request().url());
    const [limit, offset] = [Number(searchParams.get('limit')), Number(searchParams.get('offset'))];
    asked.push(`${offset}`);
    const answer = await route.fetch();
    const [first] = await answer.json();
    const names = Array.from({ length: 275 }, (_, index) => `Example List ${index + 1}`);
    const items = names.map((name) => ({ ...first, submission: null, destination: { ...first.destination, id: `platform:${name}`, name } }));
    await route.fulfill({ response: answer, json: items.slice(offset, offset + limit) });
  });
  await openAs('account', submissions);
  const ranking = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Where to list it' }) });
  await expect(ranking.getByText('275 destinations fit this product')).toBeVisible();
  expect(asked).toEqual(['0', '200']);
  await expect(ranking.getByRole('heading', { level: 3 })).toHaveCount(8);
  await ranking.getByRole('button', { name: 'Show all 275' }).click();
  await expect(ranking.getByRole('heading', { level: 3 })).toHaveCount(275);
  await expect(ranking.getByRole('heading', { name: 'Example List 275' })).toBeVisible();
});

test('a click after a lost answer asks with the same key, so it opens the entry the first click made', async ({ page, openAs }) => {
  const keys: string[] = [];
  await page.route(/\/projects\/[^/]+\/submissions$/, async (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    keys.push(route.request().headers()['idempotency-key'] ?? '');
    return keys.length === 1 ? route.abort('connectionreset') : route.fallback();
  });
  await openAs('account', submissions);
  const shelf = page.locator('article').filter({ has: page.getByRole('heading', { name: 'API Shelf' }) });
  const prepare = shelf.getByRole('button', { name: 'Prepare entry' });
  await prepare.click();
  await expect.poll(() => keys.length).toBe(1);
  await expect(prepare).toBeEnabled();
  await prepare.click();
  await expect(page.getByRole('heading', { name: 'Entry for API Shelf' })).toBeVisible();
  expect(keys[0]).not.toBe('');
  expect(keys).toEqual([keys[0], keys[0]]);
});

test('a campaign proposes targets from the ranking, and once they are approved says what each one needs next', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const campaign = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Submission plan', level: 2 }) });
  await expect(campaign.getByText(/^A submission plan picks the destinations to aim at from the ranking/)).toBeVisible();
  await campaign.getByRole('button', { name: 'Make a submission plan' }).click();
  await campaign.getByLabel('Destinations to aim at').fill('4');
  await campaign.getByLabel('Entries, at most').fill('3');
  await expect(campaign.getByText('Saving proposes destinations from the top of the ranking. Targets you approved or dropped stay as they are.')).toBeVisible();
  await noSeriousFinding(page);
  await campaign.getByRole('button', { name: 'Propose targets' }).click();

  await expect(campaign.getByText('0 of 4 targets approved')).toBeVisible();
  await expect(campaign.getByText('Ranked by fit for this product. Up to 3 entries a day. 0 sent in the last 24 hours.')).toBeVisible();
  await expect(campaign.getByText('Nothing is due. Approve targets and their entries come due at the pace of the plan.')).toBeVisible();
  const devPicks = campaign.getByRole('listitem').filter({ hasText: 'Dev Picks' });
  await devPicks.getByRole('button', { name: 'Drop' }).click();
  await expect(devPicks.getByText('Dropped')).toBeVisible();
  await campaign.getByRole('button', { name: 'Approve all 3 proposed' }).click();

  await expect(campaign.getByText('3 of 4 targets approved')).toBeVisible();
  const due = campaign.getByRole('list').first();
  await expect(due.getByRole('listitem').filter({ hasText: 'Awesome Menus' }).getByText('Review and approve the entry')).toBeVisible();
  await expect(due.getByRole('listitem').filter({ hasText: 'Menu Tools' }).getByText('Send the approved entry')).toBeVisible();
  await expect(campaign.getByText('Approved, entry draft')).toBeVisible();
  await expect(campaign.getByText('harbor-cafe.example.com had 12 referring domains when the plan started on Dec 1, 2026, read Nov 8, 2026.')).toBeVisible();
  await expect(campaign.getByText('Now: 30 referring domains, read Dec 14, 2026.')).toBeVisible();
  await expect(campaign.getByText('18 more referring domains than before.')).toBeVisible();
  await expect(campaign.getByRole('heading', { name: 'Referring domains of the product site', level: 3 })).toBeVisible();
  await noSeriousFinding(page);

  await campaign.getByRole('button', { name: 'Pause' }).click();
  await expect(campaign.getByText('The plan is paused. Nothing comes due until you resume it.')).toBeVisible();
  await campaign.getByRole('button', { name: 'Resume' }).click();
  const shelf = due.getByRole('listitem').filter({ hasText: 'API Shelf' });
  await expect(shelf.getByText('Prepare the entry')).toBeVisible();
  await shelf.getByRole('button', { name: 'Prepare entry' }).click();
  await expect(page.getByRole('heading', { name: 'Entry for API Shelf' })).toBeVisible();
});

test('local listings are read against the business details, and the directories without one are handed to the person', async ({ page, openAs }) => {
  await openAs('account', `${submissions}/local`);
  const local = page.getByRole('region', { name: 'Local listings' });
  await expect(page.getByRole('heading', { name: 'Local listings' }), 'the page says it once').toHaveCount(1);
  await local.getByLabel('Business name').fill('Harbor Cafe & Bakery');
  await local.getByLabel('Phone number').fill('+44 20 7946 0123');
  await local.getByLabel('Street and number').fill('12 Quay Street');
  await local.getByLabel('City').fill('Example Bay');
  await local.getByLabel('Postal code').fill('EX1 2AB');
  await noSeriousFinding(page);
  await local.getByRole('button', { name: 'Save the details' }).click();

  await expect(local.getByText('Harbor Cafe & Bakery, 12 Quay Street, Example Bay EX1 2AB. Phone +44 20 7946 0123.')).toBeVisible();
  const toAdd = local.getByRole('list').filter({ hasText: 'Town Pages' });
  await expect(toAdd.getByRole('link', { name: 'Add the business' })).toHaveCount(2);
  const address = local.getByLabel('Address of a listing page');
  await address.fill('https://local-maps.example.com/biz/harbor-cafe');
  await local.getByRole('button', { name: 'Add and read' }).click();
  await expect(local.getByText('Shows the same name, address and phone number.')).toBeVisible();
  await expect(toAdd.getByRole('link', { name: 'Add the business' })).toHaveCount(1);
  await address.fill('https://city-guide.test/places/harbor-cafe');
  await local.getByRole('button', { name: 'Add and read' }).click();
  await expect(local.getByText('Shows another phone number or none. Correct it on the directory.')).toBeVisible();
  await address.fill('https://walled.example.com/harbor-cafe');
  await local.getByRole('button', { name: 'Add and read' }).click();
  await expect(local.getByText('The site did not let Pinler read the page. Check it by hand.')).toBeVisible();
  await expect(local.getByText('3 listings')).toBeVisible();
  await noSeriousFinding(page);

  const walled = local.getByRole('listitem').filter({ hasText: 'walled.example.com' });
  await walled.getByRole('button', { name: 'Stop following' }).click();
  await expect(local.getByText('2 listings')).toBeVisible();
  await local.getByRole('button', { name: 'Edit' }).click();
  await local.getByLabel('Phone number').fill('+44 20 7946 0999');
  await local.getByRole('button', { name: 'Save the details' }).click();
  await expect(local.getByText('Not read since the details changed.')).toHaveCount(2);
  await local.getByRole('button', { name: 'Check the listings again' }).click();
  await expect(local.getByText('Shows the same name, address and phone number.')).toBeVisible();
});

test('a campaign is copied to another project with its drops, once that project has its product profile', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const campaign = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Submission plan', level: 2 }) });
  await campaign.getByRole('button', { name: 'Make a submission plan' }).click();
  await campaign.getByLabel('Destinations to aim at').fill('4');
  await campaign.getByLabel('Entries, at most').fill('3');
  await campaign.getByRole('button', { name: 'Propose targets' }).click();
  const devPicks = campaign.getByRole('listitem').filter({ hasText: 'Dev Picks' });
  await devPicks.getByRole('button', { name: 'Drop' }).click();
  await expect(devPicks.getByText('Dropped')).toBeVisible();

  const copy = campaign.getByRole('form', { name: 'Copy to other projects' });
  await expect(copy.getByText(/^The other projects get the same goal, size and pace/)).toBeVisible();
  await expect(copy.getByRole('button', { name: 'Copy the plan' })).toBeDisabled();
  await copy.getByRole('checkbox', { name: /^Green Bikes/ }).check();
  await copy.getByRole('button', { name: 'Copy to 1 project' }).click();
  await expect(copy.getByText('This project has no product profile yet.')).toBeVisible();

  // The other product gets its profile, and then the copy goes through.
  await page.goto('/projects/green-bikes/submissions');
  await page.getByLabel('Product name').fill('Green Routes');
  await page.getByLabel('Kind').selectOption('Web app');
  await page.getByLabel('One-line summary').fill('Plan bike routes that stay on quiet streets.');
  await page.getByLabel('Description').fill('Green Routes plans bike routes on quiet streets and shares them with a link.');
  await page.getByLabel(/^Categories/).fill('bikes, cycling, maps');
  await page.getByRole('button', { name: 'Save profile' }).click();
  await expect(page.getByRole('heading', { name: 'Where to list it' })).toBeVisible();

  await page.goto(submissions);
  await copy.getByRole('checkbox', { name: /^Green Bikes/ }).check();
  await copy.getByRole('button', { name: 'Copy to 1 project' }).click();
  const done = copy.getByRole('status');
  await expect(done).toContainText('Copied to Green Bikes.');
  await expect(done).toContainText('3 destinations proposed.');

  await page.goto('/projects/green-bikes/submissions');
  await expect(campaign.getByText('0 of 4 targets approved')).toBeVisible();
  await expect(campaign.getByRole('listitem').filter({ hasText: 'Dev Picks' }).getByText('Dropped')).toBeVisible();
});

test('one report shows every project of the workspace with its entries and its campaign', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const campaign = page.locator('section').filter({ has: page.getByRole('heading', { name: 'Submission plan', level: 2 }) });
  await campaign.getByRole('button', { name: 'Make a submission plan' }).click();
  await campaign.getByLabel('Destinations to aim at').fill('4');
  await campaign.getByLabel('Entries, at most').fill('3');
  await campaign.getByRole('button', { name: 'Propose targets' }).click();
  await expect(campaign.getByText('0 of 4 targets approved')).toBeVisible();

  const all = page.getByRole('region', { name: 'All projects' });
  await expect(all.getByText('Every project of the workspace, the newest first: its entries by stage and its submission plan.')).toBeVisible();
  const list = all.getByRole('list', { name: 'Projects and their submissions' });
  const harbor = list.getByRole('listitem').filter({ hasText: 'Harbor Cafe' });
  await expect(harbor.getByText('this project')).toBeVisible();
  await expect(harbor).toContainText('0 of 4 targets approved, up to 3 entries a day');
  const green = list.getByRole('listitem').filter({ hasText: 'Green Bikes' });
  await expect(green).toContainText('0 prepared, 0 sent, 0 listed, 0 waiting on you');
  await expect(green).toContainText('No submission plan yet');
  await noSeriousFinding(page);

  await green.getByRole('link', { name: 'Green Bikes' }).click();
  await expect(page).toHaveURL(/\/projects\/green-bikes\/submissions$/);
});

// The row as it was while the feature drew it: its names and where they lead. An entry marked nothing then.
const tabs = [
  ['Submissions', submissions],
  ['Product profile', `${submissions}/profile`],
  ['Local listings', `${submissions}/local`],
] as const;

test('one row leads to the three pages and marks the open one, and Submissions above an entry', async ({ page, openAs }) => {
  await openAs('account', submissions);
  const row = page.getByRole('main').getByRole('navigation').filter({ hasText: 'Product profile' });
  const links = row.getByRole('link');
  for (const [name, address] of tabs) {
    await row.getByRole('link', { name, exact: true }).click();
    await expect(page).toHaveURL(address);
    await expect(row.locator('[aria-current="page"]')).toHaveText([name]);
    await expect(links).toHaveText(tabs.map(([label]) => label));
    for (const [place, [, href]] of tabs.entries()) await expect(links.nth(place)).toHaveAttribute('href', href);
  }
  await page.goto(`${submissions}/entries/cafe-launches`);
  await expect(row.locator('[aria-current="page"]')).toHaveText(['Submissions']);
});
