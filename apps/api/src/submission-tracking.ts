export type ThreadKind = 'pull-request' | 'issue';

export interface ThreadReview {
  login: string;
  state: string;
  submittedAt: string;
}
export interface ThreadComment {
  login: string;
  bot: boolean;
  createdAt: string;
  url: string;
}
// A pull request or issue as GitHub shows it, reduced to what decides where a submission stands.
export interface Thread {
  url: string;
  open: boolean;
  merged: boolean;
  stateReason: string | null;
  author: string;
  reviews: ThreadReview[];
  comments: ThreadComment[];
}
export type ThreadReason = 'merged' | 'completed' | 'closed' | 'changes-requested' | 'comment' | null;
export interface ThreadOutcome {
  state: 'sent' | 'needs_you' | 'accepted' | 'declined';
  reason: ThreadReason;
  url: string;
}

function closedOutcome(kind: ThreadKind, thread: Thread): ThreadOutcome {
  if (kind === 'pull-request' && thread.merged) return { state: 'accepted', reason: 'merged', url: thread.url };
  if (kind === 'issue' && thread.stateReason === 'completed') return { state: 'accepted', reason: 'completed', url: thread.url };
  return { state: 'declined', reason: 'closed', url: thread.url };
}

// A reviewer's latest review is the one that stands.
function changesRequested(reviews: ThreadReview[]) {
  const latest = new Map<string, ThreadReview>();
  const ordered = [...reviews].sort((a, b) => a.submittedAt.localeCompare(b.submittedAt));
  for (const review of ordered) {
    const decisive = review.state === 'APPROVED' || review.state === 'CHANGES_REQUESTED' || review.state === 'DISMISSED';
    if (decisive) latest.set(review.login, review);
  }
  return [...latest.values()].some(review => review.state === 'CHANGES_REQUESTED');
}

// The person owes an answer when the last word from a human is someone else's.
function waitingComment(thread: Thread) {
  const human = thread.comments.filter(comment => !comment.bot);
  const last = human.sort((a, b) => a.createdAt.localeCompare(b.createdAt)).at(-1);
  if (!last) return null;
  if (last.login.toLowerCase() === thread.author.toLowerCase()) return null;
  return last;
}

export function threadOutcome(kind: ThreadKind, thread: Thread): ThreadOutcome {
  if (!thread.open) return closedOutcome(kind, thread);
  if (changesRequested(thread.reviews)) return { state: 'needs_you', reason: 'changes-requested', url: thread.url };
  const comment = waitingComment(thread);
  if (comment) return { state: 'needs_you', reason: 'comment', url: comment.url };
  return { state: 'sent', reason: null, url: thread.url };
}
