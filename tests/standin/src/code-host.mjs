// SPDX-License-Identifier: Apache-2.0
// A code host that remembers: branches, files and pull requests of the repositories an exchange file names.
import { createHash } from 'node:crypto';

const repositoryMembers = new Set(['defaultBranch', 'private', 'canPush', 'refusesForks', 'files', 'facts', 'releases', 'pulls']);
const digest = (text) => createHash('sha1').update(text).digest('hex');
const commitOf = (files) => digest(JSON.stringify([...files]));
const answer = (status, json, headers = {}) => ({ status, json, headers });
const notFound = () => answer(404, { message: 'Not Found' });

function newRepository(name, settings) {
  for (const member of Object.keys(settings)) {
    if (!repositoryMembers.has(member)) throw new Error('The repository "' + name + '" has the unknown member "' + member + '".');
  }
  const defaultBranch = settings.defaultBranch ?? 'main';
  const files = new Map(Object.entries(settings.files ?? {}));
  const repository = { name, defaultBranch, private: settings.private ?? false, canPush: settings.canPush ?? true,
    refusesForks: settings.refusesForks ?? false, facts: settings.facts ?? {}, releases: settings.releases ?? [],
    branches: new Map([[defaultBranch, files]]), pulls: [] };
  for (const pull of settings.pulls ?? []) addPull(repository, { state: 'open', author: 'maker', ...pull });
  return repository;
}

function addPull(repository, { number = repository.pulls.length + 1, title, body = '', state, merged = false, author, head = '',
  base = repository.defaultBranch, comments = [], reviews = [] }) {
  const pull = { number, state, merged, merged_at: merged ? '2026-12-10T09:00:00Z' : null, title, body, user: { login: author },
    head: { ref: head.split(':').at(-1), label: head }, base: { ref: base },
    html_url: 'https://github.com/' + repository.name + '/pull/' + number };
  repository.pulls.push({ pull, comments, reviews });
  return pull;
}

function readFile(repository, file, branch) {
  const content = repository.branches.get(branch)?.get(file);
  if (content === undefined) return notFound();
  const bytes = Buffer.from(content);
  return answer(200, { type: 'file', path: file, sha: digest(content), size: bytes.length, encoding: 'base64',
    content: bytes.toString('base64') });
}

function changeFile(repository, method, file, input) {
  const files = repository.branches.get(input.branch ?? repository.defaultBranch);
  if (!files) return notFound();
  const current = files.get(file);
  const stale = current !== undefined && input.sha !== digest(current);
  if (stale) return answer(409, { message: file + ' does not match ' + input.sha });
  if (method === 'DELETE') {
    const known = files.delete(file);
    return known ? answer(200, { commit: {} }) : notFound();
  }
  const content = Buffer.from(input.content, 'base64').toString('utf8');
  files.set(file, content);
  const status = current === undefined ? 201 : 200;
  return answer(status, { content: { path: file, sha: digest(content) } });
}

function createBranch(repository, { ref, sha }) {
  const name = ref.replace('refs/heads/', '');
  if (repository.branches.has(name)) return answer(422, { message: 'Reference already exists' });
  const source = [...repository.branches.values()].find((files) => commitOf(files) === sha);
  if (!source) return answer(422, { message: 'Object does not exist' });
  repository.branches.set(name, new Map(source));
  return answer(201, { ref });
}

// The branch is in the same repository, or in a fork when the head names its owner.
function createPull(host, repository, { title, body, head, base }) {
  const [owner, name] = repository.name.split('/');
  const label = head.includes(':') ? head : owner + ':' + head;
  const [from, branch] = label.split(':');
  const source = host.repository(from + '/' + name);
  if (!source?.branches.has(branch)) return answer(422, { message: 'Validation Failed' });
  return answer(201, addPull(repository, { title, body, head: label, base, state: 'open', author: host.login }));
}

function fork(host, repository) {
  if (repository.refusesForks) return answer(403, { message: 'Resource not accessible' });
  const name = host.login + '/' + repository.name.split('/')[1];
  if (!host.repository(name)) {
    const files = Object.fromEntries(repository.branches.get(repository.defaultBranch));
    host.keep(newRepository(name, { defaultBranch: repository.defaultBranch, files }));
  }
  return answer(202, { full_name: name });
}

const threadCalls = new Set(['GET pulls', 'GET pulls reviews', 'GET issues comments']);

function threadCall(repository, call, [number, part]) {
  const wanted = part ? call + ' ' + part : call;
  if (!threadCalls.has(wanted)) return null;
  const thread = repository.pulls.find(({ pull }) => String(pull.number) === number);
  if (!thread) return notFound();
  if (part === 'comments') return answer(200, thread.comments);
  if (part === 'reviews') return answer(200, thread.reviews);
  return answer(200, thread.pull);
}

function repositoryCall(host, repository, method, path, query, input) {
  const [part, ...rest] = path;
  const name = rest.join('/');
  const call = method + ' ' + (part ?? '');
  if (call === 'GET ') {
    return answer(200, { full_name: repository.name, default_branch: repository.defaultBranch, private: repository.private,
      permissions: { push: repository.canPush }, ...repository.facts });
  }
  if (call === 'GET releases') return answer(200, repository.releases);
  if (call === 'POST forks') return fork(host, repository);
  if (call === 'GET branches') {
    if (!repository.branches.has(name)) return notFound();
    return answer(200, { name, commit: { sha: commitOf(repository.branches.get(name)) } });
  }
  if (call === 'POST git' && name === 'refs') return createBranch(repository, input);
  if (call === 'GET git' && name.startsWith('ref/heads/')) {
    return repository.branches.has(name.slice('ref/heads/'.length)) ? answer(200, { ref: name }) : notFound();
  }
  if (call === 'GET contents') return readFile(repository, name, query.get('ref') ?? repository.defaultBranch);
  if (part === 'contents') return changeFile(repository, method, name, input);
  if (call === 'GET pulls' && !name) {
    const head = query.get('head');
    const pulls = repository.pulls.map(({ pull }) => pull);
    return answer(200, pulls.filter((pull) => head === null || pull.head.label === head));
  }
  if (call === 'POST pulls') return createPull(host, repository, input);
  if (call === 'PATCH pulls') {
    const thread = repository.pulls.find(({ pull }) => String(pull.number) === name);
    if (!thread) return notFound();
    return answer(200, Object.assign(thread.pull, input));
  }
  return threadCall(repository, call, rest);
}

export class CodeHost {
  origin = null;
  login = null;
  repositories = new Map();

  add({ origin, login, repositories }) {
    this.origin = origin;
    this.login = login;
    for (const [name, settings] of Object.entries(repositories)) {
      this.keep(newRepository(name, settings));
    }
  }

  keep(repository) {
    this.repositories.set(repository.name.toLowerCase(), repository);
  }

  repository(name) {
    return this.repositories.get(name.toLowerCase());
  }

  // Returns null for a call it does not know, so the request is reported like any other unknown one.
  take({ method, url, headers, body }) {
    const address = new URL(url);
    if (address.origin !== this.origin) return null;
    const signedIn = /^Bearer .+/.test(headers.authorization ?? '');
    const path = address.pathname.split('/').filter(Boolean).map(decodeURIComponent);
    if (path[0] === 'user' && method === 'GET') {
      if (!signedIn) return answer(401, { message: 'Bad credentials' });
      return answer(200, { login: this.login }, { 'x-oauth-scopes': 'repo' });
    }
    if (method === 'GET' && address.pathname === '/search/issues') return this.search(address.searchParams.get('q') ?? '');
    if (path[0] !== 'repos') return null;
    const repository = this.repository(path.slice(1, 3).join('/'));
    if (!repository) return null;
    const changes = method !== 'GET';
    const proposes = method === 'POST' && ['forks', 'pulls'].includes(path[3]);
    const allowed = signedIn && (repository.canPush || proposes);
    const refused = changes && !allowed;
    if (refused) return answer(403, { message: 'Resource not accessible' });
    return repositoryCall(this, repository, method, path.slice(3), address.searchParams, body ? JSON.parse(body) : {});
  }
  // Finds pull requests of the repositories a search names, by the words it puts in quotes.
  search(text) {
    const names = [...text.matchAll(/repo:(\S+)/g)].map((match) => match[1].toLowerCase());
    const words = [...text.matchAll(/"([^"]+)"/g)].map((match) => match[1].toLowerCase());
    const found = names.flatMap((name) => this.repository(name)?.pulls ?? []).map(({ pull }) => pull)
      .filter((pull) => words.every((word) => (pull.title + ' ' + pull.body).toLowerCase().includes(word)));
    return answer(200, { total_count: found.length, items: found.map((pull) => ({ html_url: pull.html_url, state: pull.state,
      title: pull.title, pull_request: { merged_at: pull.merged_at } })) });
  }
}
