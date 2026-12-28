import { mcpListingUrl, mcpRegistryOrigin, type PreparedChange } from '@ever-pinler/destinations';

// Browsers and GitHub refuse very long addresses, so a prefilled link longer than this falls back to the plain page.
const longestLink = 8000;

// A file or folder name may hold a space, # or ?, which would end the path of the link early.
function github(...parts: string[]) {
  const segments = parts.join('/').split('/');
  return 'https://github.com/' + segments.map(encodeURIComponent).join('/');
}

function prefilled(page: string, query: URLSearchParams) {
  const link = page + '?' + query.toString();
  if (link.length > longestLink) return page;
  return link;
}

function issueLink(issue: NonNullable<PreparedChange['issue']>) {
  const query = new URLSearchParams({ title: issue.title, body: issue.body });
  if (issue.form) query.set('template', issue.form);
  return prefilled(github(issue.repository, 'issues', 'new'), query);
}

function newFileLink(repository: string, branch: string, file: string, content: string) {
  const slash = file.lastIndexOf('/');
  const folder = file.slice(0, slash + 1);
  const name = file.slice(slash + 1);
  const query = new URLSearchParams({ filename: name, value: content });
  return prefilled(github(repository, 'new', branch, folder), query);
}

// The page where the person sends the prepared change by hand, with as much of it filled in as GitHub allows.
export function manualLink(change: PreparedChange): string | null {
  if (change.form) return change.form.url;
  if (change.issue) return issueLink(change.issue);
  const { repository, file, base } = change;
  if (!repository || !file || !base) return null;
  if (change.content !== null) return newFileLink(repository, base.branch, file, change.content);
  return github(repository, 'edit', base.branch, file);
}

export type ReceiptKind = 'pull-request' | 'issue' | 'form' | 'listing';
export interface Receipt { kind: ReceiptKind; url: string; number?: number }

function escaped(value: string) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function numbered(url: string, repository: string, kind: 'pull' | 'issues') {
  const pattern = new RegExp('^https://github\\.com/' + escaped(repository) + '/' + kind + '/(\\d+)/?$', 'i');
  const match = pattern.exec(url);
  if (!match) return null;
  return Number(match[1]);
}

function example(repository: string, kind: 'pull' | 'issues') {
  return 'https://github.com/' + repository + '/' + kind + '/123';
}

export function siteHost(url: string) {
  try {
    const address = new URL(url);
    if (address.protocol !== 'https:') return null;
    return address.hostname.toLowerCase().replace(/^www\./, '');
  } catch {
    return null;
  }
}

// A page on the destination's own site or one of its subdomains. Pinler reads listing pages only there.
export function onSite(url: string, site: string) {
  const host = siteHost(url);
  const own = siteHost(site);
  if (!host || !own) return false;
  return host === own || host.endsWith('.' + own);
}

// The host and path of an https address, whatever its query or fragment.
function pageOf(url: string) {
  const host = siteHost(url);
  if (!host) return null;
  return host + new URL(url).pathname.replace(/\/+$/, '');
}

// The form's own page, such as its thank-you answer or a comment on the issue that serves as the form, is a
// confirmation, even when the form sits on the destination's site.
function onFormPage(change: PreparedChange, url: string) {
  if (!change.form) return false;
  const page = pageOf(url);
  if (page === null) return false;
  return page === pageOf(change.form.url);
}

// The registry's address of the server, in whichever API version the agent read it from.
function namesServer(url: string, name: string) {
  let path: string;
  try {
    const address = new URL(url);
    if (address.origin !== mcpRegistryOrigin) return false;
    path = decodeURIComponent(address.pathname).toLowerCase();
  } catch {
    return false;
  }
  const server = '/servers/' + name.toLowerCase();
  return path.endsWith(server) || path.includes(server + '/');
}

// A recorded address must be on the destination itself, so one from another repository cannot mark the submission as sent.
// A form's address on the destination's own site is its listing page, which Pinler follows; any other is a confirmation.
export function receiptFor(change: PreparedChange, url: string, site: string | null = null): Receipt | string {
  if (change.method === 'github-pull-request' && change.repository) {
    const number = numbered(url, change.repository, 'pull');
    if (number === null) return 'Give the address of the pull request on ' + change.repository + ', such as ' + example(change.repository, 'pull') + '.';
    return { kind: 'pull-request', url: github(change.repository, 'pull', String(number)), number };
  }
  if (change.method === 'github-issue' && change.issue) {
    const number = numbered(url, change.issue.repository, 'issues');
    if (number === null) return 'Give the address of the issue on ' + change.issue.repository + ', such as ' + example(change.issue.repository, 'issues') + '.';
    return { kind: 'issue', url: github(change.issue.repository, 'issues', String(number)), number };
  }
  if (change.method === 'web-form') {
    if (!url.startsWith('https://')) return 'Give the https address of the listing or of the confirmation page.';
    const listing = site !== null && onSite(url, site);
    if (listing && !onFormPage(change, url)) return { kind: 'listing', url };
    return { kind: 'form', url };
  }
  if (change.method === 'registry-api' && change.registry) {
    const listing = mcpListingUrl(change.registry.name);
    if (!namesServer(url, change.registry.name)) return 'Give the registry address of ' + change.registry.name + ', such as ' + listing + '.';
    return { kind: 'listing', url: listing };
  }
  return 'This destination is not sent through a pull request, an issue, a form or a registry.';
}

// One pull request or issue can be written with another letter case or a trailing slash, and stays the same receipt.
export function sameReceipt(recorded: Omit<Receipt, 'kind'> & { kind: string }, given: Receipt) {
  if (recorded.kind !== given.kind) return false;
  if (given.number === undefined) return recorded.url === given.url;
  return recorded.number === given.number;
}

function pullRequestSteps(change: PreparedChange, repository: string, base: string) {
  const steps = ['Fork ' + repository + ' with your own GitHub login if you cannot push to it.',
    'Create the branch ' + change.branch + ' from ' + base + '.'];
  if (change.content !== null) {
    steps.push('Create the file ' + change.file + ' with exactly the prepared content.');
  } else {
    steps.push('In ' + change.file + ', insert the prepared entry as line ' + change.line
      + ', between the lines shown as before and after. Change nothing else.');
  }
  steps.push('Commit, push and open a pull request against ' + base + ' with the prepared title and body.');
  steps.push('If a pull request from ' + change.branch + ' is already open, record that one instead of opening another.');
  return steps;
}

// The registry trusts the GitHub login that owns the repository, so the person's agent publishes. Pinler never does.
function registrySteps(name: string) {
  return [
    'Install mcp-publisher from the registry\'s releases if this machine does not have it.',
    'In the server\'s repository, add the ownership marker for ' + name + ': "mcpName": "' + name + '" in package.json for npm, '
      + 'a line "mcp-name: ' + name + '" in the README for PyPI, or the registry\'s name label on a container image. Publish that release.',
    'Run mcp-publisher init in the repository, then set name, description, repository and websiteUrl in server.json '
      + 'to the prepared content. Keep the version and packages it filled in from the release.',
    'Run mcp-publisher login github and sign in with the GitHub account that owns the repository, then run mcp-publisher publish.',
    'Call record_submission_result with ' + mcpListingUrl(name) + '.',
  ];
}

// What an agent does with the person's own GitHub login. Pinler never receives that login.
export function agentSteps(change: PreparedChange): string[] {
  const record = 'Call record_submission_result with the address you got.';
  if (change.method === 'github-pull-request') {
    if (!change.repository || !change.base) return [];
    return [...pullRequestSteps(change, change.repository, change.base.branch), record];
  }
  if (change.method === 'github-issue' && change.issue) {
    return ['Open an issue on ' + change.issue.repository + ' with the prepared title and body.', record];
  }
  if (change.method === 'web-form' && change.form) {
    return ['Open ' + change.form.url + ' in the person\'s own browser and fill it in from the prepared entry and the profile.',
      'Let the person submit the form.', 'Call record_submission_result with the listing or confirmation address.'];
  }
  if (change.method === 'registry-api' && change.registry) return registrySteps(change.registry.name);
  return [];
}
