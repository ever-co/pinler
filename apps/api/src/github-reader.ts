import { BadGatewayException, BadRequestException, Injectable } from '@nestjs/common';
import type { RepositoryFacts, TargetFile } from '@ever-pinler/destinations';
import type { Thread, ThreadComment, ThreadKind, ThreadReview } from './submission-tracking.js';

type Row = Record<string, unknown>;
const maxFileBytes = 5_000_000;
const releasesPerPage = 100;
const maxResponseBytes = 10_000_000;
const tooLarge = () => new BadGatewayException('GitHub sent more than 10 MB in one answer.');

// GitHub decides how much it sends. Reading stops past the limit, so one answer cannot fill the server's memory.
async function boundedText(response: Response) {
  const declared = Number(response.headers.get('content-length') ?? '0');
  if (declared > maxResponseBytes) throw tooLarge();
  if (!response.body) return '';
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (let part = await reader.read(); !part.done; part = await reader.read()) {
    total += part.value.byteLength;
    if (total > maxResponseBytes) {
      await reader.cancel();
      throw tooLarge();
    }
    chunks.push(part.value);
  }
  return Buffer.concat(chunks).toString('utf8');
}

export function githubApiOrigin() {
  return (process.env.PINLER_GITHUB_API_URL || 'https://api.github.com').replace(/\/+$/, '');
}

export async function boundedJson(response: Response) {
  return JSON.parse(await boundedText(response)) as unknown;
}
const number = (value: unknown) => typeof value === 'number' && Number.isFinite(value) ? value : null;
const string = (value: unknown) => typeof value === 'string' && value ? value : null;

function lastPage(link: string | null) {
  const last = /<([^>]+)>;\s*rel="last"/.exec(link ?? '');
  const page = /[?&]page=(\d+)/.exec(last?.[1] ?? '');
  if (!page) return null;
  const value = Number(page[1]);
  if (value < 2) return null;
  return value;
}

export interface PullRequestMention {
  url: string;
  state: 'open' | 'closed';
  merged: boolean;
  title: string;
}

// Every call here is a GET. Preparing a submission must never change anything on GitHub.
@Injectable()
export class GitHubReader {
  private get origin() { return githubApiOrigin(); }

  private async get(path: string, accept = 'application/vnd.github+json') {
    const headers: Record<string, string> = { accept, 'x-github-api-version': '2022-11-28', 'user-agent': 'EverPinler/0.1' };
    // An operator token only raises the read rate limit. It never acts for a user.
    const token = process.env.PINLER_GITHUB_READ_TOKEN;
    if (token) headers.authorization = 'Bearer ' + token;
    let response: Response;
    try {
      response = await fetch(this.origin + path, { headers, redirect: 'follow', signal: AbortSignal.timeout(15000) });
    } catch {
      throw new BadGatewayException('GitHub could not be reached. Try again later.');
    }
    const limited = response.status === 429 || (response.status === 403 && response.headers.get('x-ratelimit-remaining') === '0');
    if (limited) throw new BadGatewayException('GitHub is limiting requests from this server. Try again in an hour.');
    return response;
  }

  private async read(path: string) {
    const response = await this.get(path);
    if (response.status === 404) return null;
    if (!response.ok) throw new BadGatewayException('GitHub returned an error for ' + path.split('?')[0] + '.');
    return response;
  }

  private async json(path: string): Promise<Row | Row[] | null> {
    const response = await this.read(path);
    if (!response) return null;
    return await boundedJson(response) as Row | Row[];
  }

  // Releases come newest first, a hundred to a page. With more pages, the last one holds the oldest release.
  private async releases(fullName: string) {
    const path = '/repos/' + fullName + '/releases?per_page=' + releasesPerPage;
    const response = await this.read(path);
    if (!response) return null;
    const first = await boundedJson(response);
    const newest = Array.isArray(first) ? first as Row[] : [];
    const page = lastPage(response.headers.get('link'));
    if (page === null) return { count: newest.length, oldest: newest };
    const last = await this.json(path + '&page=' + page);
    const oldest = Array.isArray(last) ? last : [];
    return { count: (page - 1) * releasesPerPage + oldest.length, oldest };
  }

  async repository(fullName: string) {
    const row = await this.json('/repos/' + fullName);
    if (!row || Array.isArray(row)) return null;
    return row;
  }

  async facts(fullName: string): Promise<RepositoryFacts | null> {
    const repository = await this.repository(fullName);
    if (!repository) return null;
    const releases = await this.releases(fullName);
    const published = (releases?.oldest ?? []).map(release => string(release.published_at))
      .filter((value): value is string => value !== null).sort();
    const license = repository.license as Row | null;
    const spdx = string(license?.spdx_id);
    return {
      createdAt: string(repository.created_at), stars: number(repository.stargazers_count), forks: number(repository.forks_count),
      license: spdx === 'NOASSERTION' ? string(license?.name) : spdx, archived: repository.archived === true,
      releaseCount: releases?.count ?? null, firstReleaseAt: published[0] ?? null,
      pushedAt: string(repository.pushed_at),
    };
  }

  // Fetch resolves dot segments, so one left in a path would read outside the repository.
  private contents(fullName: string, path: string) {
    const segments = path.split('/');
    const unsafe = segments.some(segment => segment === '' || segment === '.' || segment === '..');
    if (unsafe) throw new BadRequestException('The file path is not valid.');
    return '/repos/' + fullName + '/contents/' + segments.map(encodeURIComponent).join('/');
  }

  async file(fullName: string, path: string): Promise<TargetFile | null> {
    const contents = this.contents(fullName, path);
    const repository = await this.repository(fullName);
    const branch = string(repository?.default_branch);
    if (!branch) return null;
    const location = contents + '?ref=' + encodeURIComponent(branch);
    const meta = await this.json(location);
    if (!meta || Array.isArray(meta) || meta.type !== 'file' || typeof meta.sha !== 'string') return null;
    if (typeof meta.size === 'number' && meta.size > maxFileBytes) throw new BadGatewayException('The list file is larger than 5 MB.');
    let content: string;
    if (meta.encoding === 'base64' && typeof meta.content === 'string' && meta.content) {
      content = Buffer.from(meta.content, 'base64').toString('utf8');
    } else {
      const raw = await this.get(location, 'application/vnd.github.raw+json');
      if (!raw.ok) return null;
      content = await boundedText(raw);
    }
    return { branch, sha: meta.sha, content };
  }

  // The commit a new entry file would branch from.
  async head(fullName: string): Promise<TargetFile | null> {
    const repository = await this.repository(fullName);
    const branch = string(repository?.default_branch);
    if (!branch) return null;
    const row = await this.json('/repos/' + fullName + '/branches/' + encodeURIComponent(branch));
    const commit = !row || Array.isArray(row) ? null : row.commit as Row | null;
    const sha = string(commit?.sha);
    if (!sha) return null;
    return { branch, sha, content: '' };
  }

  async exists(fullName: string, path: string) {
    const response = await this.get(this.contents(fullName, path));
    if (response.status === 404) return false;
    if (!response.ok) throw new BadGatewayException('GitHub returned an error while checking ' + path + '.');
    return true;
  }

  // Comments come oldest first, a hundred to a page. The last page holds the latest word.
  private async latestComments(fullName: string, number: number): Promise<ThreadComment[]> {
    const path = '/repos/' + fullName + '/issues/' + number + '/comments?per_page=100';
    const response = await this.read(path);
    if (!response) return [];
    let rows = await boundedJson(response);
    const page = lastPage(response.headers.get('link'));
    if (page !== null) rows = await this.json(path + '&page=' + page);
    const comments = Array.isArray(rows) ? rows as Row[] : [];
    return comments.map(comment => {
      const user = (comment.user ?? {}) as Row;
      const login = string(user.login) ?? '';
      return { login, bot: user.type === 'Bot' || login.endsWith('[bot]'), createdAt: string(comment.created_at) ?? '',
        url: string(comment.html_url) ?? '' };
    });
  }

  private async reviews(fullName: string, number: number): Promise<ThreadReview[]> {
    const rows = await this.json('/repos/' + fullName + '/pulls/' + number + '/reviews?per_page=100');
    const reviews = Array.isArray(rows) ? rows : [];
    return reviews.map(review => ({ login: string((review.user as Row | null)?.login) ?? '', state: string(review.state) ?? '',
      submittedAt: string(review.submitted_at) ?? '' }));
  }

  // A pull request or issue a submission was sent as. Null when GitHub has no such thread.
  async thread(fullName: string, kind: ThreadKind, number: number): Promise<Thread | null> {
    const resource = kind === 'pull-request' ? 'pulls' : 'issues';
    const row = await this.json('/repos/' + fullName + '/' + resource + '/' + number);
    if (!row || Array.isArray(row)) return null;
    const isPullRequest = kind === 'pull-request';
    const reviews = isPullRequest ? await this.reviews(fullName, number) : [];
    return {
      url: string(row.html_url) ?? '', open: row.state === 'open', merged: Boolean(row.merged_at),
      stateReason: string(row.state_reason), author: string((row.user as Row | null)?.login) ?? '',
      reviews, comments: await this.latestComments(fullName, number),
    };
  }

  // Earlier pull requests for the same product, so the person sees a previous refusal before trying again.
  async mentions(fullName: string, term: string): Promise<PullRequestMention[] | null> {
    const query = 'repo:' + fullName + ' is:pr "' + term.replace(/"/g, '') + '"';
    try {
      const result = await this.json('/search/issues?per_page=5&q=' + encodeURIComponent(query));
      if (!result || Array.isArray(result) || !Array.isArray(result.items)) return null;
      return (result.items as Row[]).map(item => ({
        url: String(item.html_url), state: item.state === 'open' ? 'open' : 'closed',
        merged: Boolean((item.pull_request as Row | undefined)?.merged_at), title: String(item.title),
      }));
    } catch {
      return null;
    }
  }
}
