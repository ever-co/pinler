import type { PreparedChange } from '@ever-pinler/destinations';
import { GitHubStepError, type GitHubAccount, type GitHubThread } from './github-account.js';

export interface SendReceipt {
  kind: 'pull-request' | 'issue';
  url: string;
  number: number;
}
export interface SendTarget {
  change: PreparedChange;
  // Unique to the submission, so a list declined before never answers for a new send.
  branch: string;
  requestedAt: Date;
}
interface Written {
  path: string;
  content: string;
  original: string | null;
}

const asReceipt = (kind: SendReceipt['kind'], found: GitHubThread): SendReceipt => ({ kind, url: found.url, number: found.number });

export function sendBranch(change: PreparedChange, submissionId: string) {
  return (change.branch ?? 'pinler/add') + '-' + submissionId.slice(0, 8);
}

// What the submission already opened on GitHub, found again after an interrupted send.
export async function findSent(account: GitHubAccount, token: string, login: string, target: SendTarget) {
  const { change } = target;
  if (change.method === 'github-issue' && change.issue) {
    // GitHub keeps whole seconds and its clock is not ours, so the window opens a minute early.
    const since = new Date(target.requestedAt.getTime() - 60_000);
    const found = await account.findIssue(token, change.issue.repository, { login, title: change.issue.title, since });
    if (!found) return null;
    return asReceipt('issue', found);
  }
  if (!change.repository) return null;
  const found = await account.findPull(token, change.repository, login + ':' + target.branch);
  if (!found) return null;
  return asReceipt('pull-request', found);
}

// Forks the list, writes the approved file on a branch of the fork and opens the pull request. Every step can run again.
export async function sendOnGitHub(account: GitHubAccount, token: string, target: SendTarget, written: Written | null): Promise<SendReceipt> {
  const { change } = target;
  if (change.method === 'github-issue' && change.issue) {
    const opened = await account.openIssue(token, change.issue.repository, { title: change.issue.title, body: change.issue.body });
    return asReceipt('issue', opened);
  }
  const ready = change.repository && change.base && change.pullRequest && written;
  if (!ready) throw new GitHubStepError('This entry has no pull request to open.', false);
  const upstream = change.repository!;
  const baseBranch = change.base!.branch;
  const fork = await account.fork(token, upstream);
  const head = await account.branchHead(token, upstream, baseBranch);
  await account.ensureBranch(token, fork, target.branch, head, baseBranch);
  const current = await account.readFile(token, fork, written!.path, target.branch);
  const done = current?.content === written!.content;
  if (!done) {
    // The branch must still hold the file the entry was placed in, or the write would drop someone else's change.
    const moved = (current?.content ?? null) !== written!.original;
    if (moved) throw new GitHubStepError('The list changed while the entry was being sent. Pinler tries again shortly.', true);
    await account.writeFile(token, fork, written!.path, { branch: target.branch, content: written!.content,
      message: change.pullRequest!.title, sha: current?.sha });
  }
  const owner = fork.split('/')[0]!;
  const opened = await account.openPull(token, upstream, { title: change.pullRequest!.title, body: change.pullRequest!.body,
    head: owner + ':' + target.branch, base: baseBranch });
  return asReceipt('pull-request', opened);
}
