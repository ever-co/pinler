export const researchQuestions = {
  newResearch: 'Start new research',
  visibility: 'Summarize visibility',
  topicGaps: 'Find buyer questions with citation gaps',
  auditHistory: 'Review recent site audits',
  actions: 'Review the action plan',
  runs: 'Show recent research',
  watchlist: 'Show saved checks',
  briefs: 'Find research briefs'
} as const;
export type ResearchIntent = keyof typeof researchQuestions | 'find';
export type ChatLink = { label: string; path: string };
export interface ResearchCommand {
  kind: 'run-watch' | 'prepare-brief';
  id: string;
  label: string;
}
export interface ChatReply {
  text: string;
  links: ChatLink[];
  form?: 'new-research';
  commands?: ResearchCommand[];
}
export function isResearchIntent(value: unknown): value is ResearchIntent {
  return typeof value === 'string' && (value === 'find' || Object.hasOwn(researchQuestions, value));
}
