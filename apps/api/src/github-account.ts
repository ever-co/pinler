import { BadGatewayException, BadRequestException, Injectable } from '@nestjs/common';
import { boundedJson, githubApiOrigin } from './github-reader.js';

export interface GitHubIdentity {
  login: string;
  scopes: string[];
}
export interface GitHubThread {
  url: string;
  number: number;
  title?: string;
}
export interface GitHubRepository {
  defaultBranch: string;
  canPush: boolean;
  private: boolean;
}

// A step GitHub refused or could not finish. A step that can be retried leaves nothing half done on GitHub.
export class GitHubStepError extends Error {
  constructor(message: string, readonly retry: boolean) {
    super(message);
  }
}

type Row = Record<string, unknown>;
const path = (value: string) => value.split('/').map(encodeURIComponent).join('/');

function refusal(status: number, what: string) {
  if (status === 401) return new GitHubStepError('GitHub refused the connected token. Connect GitHub again under Workspace providers.', false);
  if (status === 403) {
    return new GitHubStepError('GitHub did not let this account ' + what + '. The list\'s organization may block outside apps, '
      + 'or the token lost the public_repo scope.', false);
  }
  const retry = status === 404 || status === 409 || status === 429 || status >= 500;
  return new GitHubStepError('GitHub answered ' + status + ' while trying to ' + what + '.', retry);
}

function thread(row: Row): GitHubThread {
  const url = row.html_url;
  const number = row.number;
  if (typeof url !== 'string' || typeof number !== 'number') throw new GitHubStepError('GitHub did not return the address.', true);
  const found: GitHubThread = { url, number };
  if (typeof row.title === 'string') found.title = row.title;
  return found;
}

// Calls GitHub with the token a person connected, so everything it does shows on GitHub as that person's own action.
// Redirects are refused: a redirected write would turn into a read without saying so.
@Injectable()
export class GitHubAccount {
  private async call(token: string, method: string, route: string, body?: unknown) {
    const headers: Record<string, string> = { accept: 'application/vnd.github+json', 'x-github-api-version': '2022-11-28',
      'user-agent': 'EverPinler/0.1', authorization: 'Bearer ' + token };
    if (body !== undefined) headers['content-type'] = 'application/json';
    try {
      return await fetch(githubApiOrigin() + route, { method, headers, redirect: 'error', signal: AbortSignal.timeout(20000),
        body: body === undefined ? undefined : JSON.stringify(body) });
    } catch {
      throw new GitHubStepError('GitHub could not be reached.', true);
    }
  }

  private async json(token: string, method: string, route: string, what: string, body?: unknown) {
    const response = await this.call(token, method, route, body);
    if (!response.ok) throw refusal(response.status, what);
    return boundedJson(response) as Promise<Row | Row[]>;
  }

  async identify(token: string): Promise<GitHubIdentity> {
    let response: Response;
    try {
      response = await this.call(token, 'GET', '/user');
    } catch {
      throw new BadGatewayException('GitHub could not be reached. Try again later.');
    }
    if (response.status === 401) throw new BadRequestException('GitHub refused this token. Check that it was copied whole and has not expired.');
    if (!response.ok) throw new BadGatewayException('GitHub returned an error while checking the token.');
    const user = await boundedJson(response) as { login?: unknown };
    if (typeof user.login !== 'string' || !user.login) throw new BadGatewayException('GitHub did not name the account of this token.');
    const scopes = (response.headers.get('x-oauth-scopes') ?? '').split(',').map(scope => scope.trim()).filter(Boolean);
    return { login: user.login, scopes };
  }

  // GitHub returns the existing fork when the account already has one.
  async fork(token: string, upstream: string) {
    const row = await this.json(token, 'POST', '/repos/' + upstream + '/forks', 'fork ' + upstream, { default_branch_only: true }) as Row;
    if (typeof row.full_name !== 'string') throw new GitHubStepError('GitHub did not name the fork.', true);
    return row.full_name;
  }

  async branchHead(token: string, repository: string, branch: string) {
    const row = await this.json(token, 'GET', '/repos/' + repository + '/branches/' + encodeURIComponent(branch),
      'read ' + repository) as Row;
    const commit = row.commit as Row | undefined;
    if (typeof commit?.sha !== 'string') throw new GitHubStepError('GitHub did not return the branch head.', true);
    return commit.sha;
  }

  // An existing branch is kept as it is, so a repeated send writes to the same branch.
  async ensureBranch(token: string, fork: string, branch: string, sha: string, defaultBranch: string) {
    const route = '/repos/' + fork + '/git/refs';
    const body = { ref: 'refs/heads/' + branch, sha };
    let response = await this.call(token, 'POST', route, body);
    if (response.status === 422) {
      const existing = await this.call(token, 'GET', '/repos/' + fork + '/git/ref/heads/' + path(branch));
      if (existing.ok) return;
      // A fork made long ago lacks the list's latest commit until it is brought up to date.
      const synced = await this.call(token, 'POST', '/repos/' + fork + '/merge-upstream', { branch: defaultBranch });
      if (!synced.ok) throw refusal(synced.status, 'update the fork ' + fork);
      response = await this.call(token, 'POST', route, body);
    }
    if (!response.ok) throw refusal(response.status, 'create the branch ' + branch);
  }

  async readFile(token: string, repository: string, file: string, ref: string) {
    const response = await this.call(token, 'GET', '/repos/' + repository + '/contents/' + path(file) + '?ref=' + encodeURIComponent(ref));
    if (response.status === 404) return null;
    if (!response.ok) throw refusal(response.status, 'read ' + file);
    const row = await boundedJson(response) as Row;
    if (typeof row.sha !== 'string') throw new GitHubStepError('GitHub did not return the file.', true);
    let content: string | null = null;
    if (row.encoding === 'base64' && typeof row.content === 'string') content = Buffer.from(row.content, 'base64').toString('utf8');
    return { sha: row.sha, content };
  }

  async writeFile(token: string, repository: string, file: string, change: { branch: string; content: string; message: string; sha?: string }) {
    const body: Row = { message: change.message, branch: change.branch, content: Buffer.from(change.content, 'utf8').toString('base64') };
    if (change.sha) body.sha = change.sha;
    await this.json(token, 'PUT', '/repos/' + repository + '/contents/' + path(file), 'write ' + file, body);
  }

  // Null when the repository does not exist or this account cannot see it: GitHub answers 404 to both.
  async repository(token: string, repository: string): Promise<GitHubRepository | null> {
    const response = await this.call(token, 'GET', '/repos/' + repository);
    if (response.status === 404) return null;
    if (!response.ok) throw refusal(response.status, 'read ' + repository);
    const row = await boundedJson(response) as Row;
    const permissions = row.permissions as Row | undefined;
    if (typeof row.default_branch !== 'string') throw new GitHubStepError('GitHub did not name the default branch.', true);
    return { defaultBranch: row.default_branch, canPush: permissions?.push === true, private: row.private === true };
  }

  async deleteFile(token: string, repository: string, file: string, change: { branch: string; message: string; sha: string }) {
    await this.json(token, 'DELETE', '/repos/' + repository + '/contents/' + path(file), 'remove ' + file, change);
  }

  async pullState(token: string, repository: string, number: number) {
    const row = await this.json(token, 'GET', '/repos/' + repository + '/pulls/' + number,
      'read the pull request ' + repository + '#' + number) as Row;
    const head = row.head as Row | undefined;
    const target = row.base as Row | undefined;
    let branch: string | null = null;
    if (typeof head?.ref === 'string') branch = head.ref;
    let base: string | null = null;
    if (typeof target?.ref === 'string') base = target.ref;
    return { open: row.state === 'open', branch, base };
  }

  async findPull(token: string, upstream: string, head: string): Promise<GitHubThread | null> {
    const rows = await this.json(token, 'GET', '/repos/' + upstream + '/pulls?state=all&per_page=1&head=' + encodeURIComponent(head),
      'read the pull requests of ' + upstream);
    if (!Array.isArray(rows) || !rows[0]) return null;
    return thread(rows[0]);
  }

  // A pull request from a fork lets the list's maintainers fix it up. One from a branch of the same repository needs
  // no such grant.
  async openPull(token: string, upstream: string, pull: { title: string; body: string; head: string; base: string },
    fromFork = true) {
    const body: Row = { ...pull };
    if (fromFork) body.maintainer_can_modify = true;
    const row = await this.json(token, 'POST', '/repos/' + upstream + '/pulls', 'open a pull request on ' + upstream, body);
    return thread(row as Row);
  }

  async retitlePull(token: string, repository: string, number: number, title: string) {
    await this.json(token, 'PATCH', '/repos/' + repository + '/pulls/' + number,
      'rename the pull request ' + repository + '#' + number, { title });
  }

  // The newest issues this account opened on the list since the send began, to find one a repeated send already opened.
  async findIssue(token: string, repository: string, issue: { login: string; title: string; since: Date }): Promise<GitHubThread | null> {
    const rows = await this.json(token, 'GET', '/repos/' + repository + '/issues?state=all&per_page=100&creator='
      + encodeURIComponent(issue.login), 'read the issues of ' + repository);
    if (!Array.isArray(rows)) return null;
    const opened = (row: Row) => typeof row.created_at === 'string' && Date.parse(row.created_at) >= issue.since.getTime();
    const match = rows.find(row => row.title === issue.title && !row.pull_request && opened(row));
    if (!match) return null;
    return thread(match);
  }

  async openIssue(token: string, repository: string, issue: { title: string; body: string }) {
    const row = await this.json(token, 'POST', '/repos/' + repository + '/issues', 'open an issue on ' + repository, issue);
    return thread(row as Row);
  }
}
