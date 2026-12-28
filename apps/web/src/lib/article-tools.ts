export interface ArticleTool {
  title: string;
  html: string;
  height: number;
}

export const toolHeights = { min: 120, max: 2000, fallback: 480 };

// An empty height takes the default. Anything else must be a whole number of pixels in range.
export function toolHeight(value: string) {
  const text = value.trim();
  if (!text) return toolHeights.fallback;
  if (!/^\d+$/.test(text)) return null;
  const height = Number(text);
  const tooSmall = height < toolHeights.min;
  const tooLarge = height > toolHeights.max;
  if (tooSmall || tooLarge) return null;
  return height;
}

// A tool with a check marked to fix may send what is typed into it elsewhere, so it does not run in the workspace.
export function toolRuns(checks: { code: string; severity: string }[]) {
  return !checks.some(check => check.severity === 'blocking' && check.code.startsWith('tool-'));
}

export function toolLine(tool: Pick<ArticleTool, 'title' | 'height'>) {
  return tool.title + ' · ' + tool.height + ' pixels high';
}

export const toolDescriptionLength = 300;

export type ToolWritingState = 'queued' | 'running' | 'done' | 'failed';
export interface ToolWritingJob {
  id: string;
  articleId: string;
  writerId: string;
  description: string;
  height: number | null;
  revision: number;
  state: ToolWritingState;
  error: string | null;
  checks: { code: string; severity: string; message: string }[];
  savedRevision: number | null;
  model: string | null;
  inputTokens: number | null;
  outputTokens: number | null;
  requestedAt: string;
  startedAt: string | null;
  finishedAt: string | null;
}

type ToolWritingHolder = { toolWriting: Pick<ToolWritingJob, 'state'> | null };

export function toolWritingUnderway(job: Pick<ToolWritingJob, 'state'> | null | undefined) {
  if (!job) return false;
  return job.state === 'queued' || job.state === 'running';
}

// A tool that stopped being written left a new version, or a failure, behind.
export function toolWritingFinished(before: ToolWritingHolder | undefined, next: ToolWritingHolder) {
  const wasUnderway = toolWritingUnderway(before?.toolWriting);
  const isUnderway = toolWritingUnderway(next.toolWriting);
  return wasUnderway && !isUnderway;
}

// A finished attempt stays in view until the article moves on: past the version it wrote, or edited after it failed.
export function toolWritingShown(job: Pick<ToolWritingJob, 'state' | 'savedRevision' | 'finishedAt'>,
  article: { revision: number; updatedAt: string }) {
  if (toolWritingUnderway(job)) return true;
  if (job.state === 'done') return job.savedRevision === article.revision;
  if (!job.finishedAt) return false;
  return Date.parse(job.finishedAt) >= Date.parse(article.updatedAt);
}

export function toolWritingLine(job: Pick<ToolWritingJob, 'state' | 'writerId' | 'savedRevision'>,
  writers: { id: string; name: string }[]) {
  const name = writers.find(writer => writer.id === job.writerId)?.name ?? 'The writing model';
  if (job.state === 'queued') return name + ' starts on the tool in a moment.';
  if (job.state === 'running') return name + ' is writing the tool. This takes a minute or two.';
  if (job.state === 'failed') return 'The last attempt to write the tool failed.';
  if (job.savedRevision === null) return name + ' wrote the tool.';
  return name + ' wrote the tool in version ' + job.savedRevision + '. Try it here, then approve the article.';
}

// Only what the model account reported. Nothing is shown when it reported nothing.
export function toolWritingTokens(job: Pick<ToolWritingJob, 'inputTokens' | 'outputTokens'>) {
  const reported = job.inputTokens !== null || job.outputTokens !== null;
  if (!reported) return null;
  const total = (job.inputTokens ?? 0) + (job.outputTokens ?? 0);
  return 'It used ' + total.toLocaleString('en-US') + ' tokens on your model account.';
}
