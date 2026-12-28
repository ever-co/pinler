// SPDX-License-Identifier: Apache-2.0
/** The names under which this section keeps what it read, so one change marks everything it touched as old. */
export const keys = {
  questions: (project: string) => ['buyer-questions', project] as const,
  citedPages: (project: string, ...rest: readonly unknown[]) => ['cited-pages', project, ...rest] as const,
  prospects: (project: string, ...rest: readonly unknown[]) => ['prospects', project, ...rest] as const,
  targeting: (project: string) => ['outreach-targeting', project] as const,
  /** The server closes the pitches of a prospect that is skipped, blocked or left out. */
  pitches: (project: string, ...rest: readonly unknown[]) => ['pitches', project, ...rest] as const,
  pitch: (project: string, ...pitch: readonly string[]) => ['pitch', project, ...pitch] as const,
  /** The text to send, by the content that was approved: another approval is another text. */
  handoff: (project: string, pitch: string, contentHash: string) => ['pitch-handoff', project, pitch, contentHash] as const,
  contacts: (project: string, prospect: string) => ['prospect-contacts', project, prospect] as const,
  sender: (project: string) => ['outreach-sender', project] as const,
  followUps: (project: string) => ['outreach-follow-ups', project] as const,
  threads: (project: string) => ['outreach-threads', project] as const,
  thread: (project: string, ...thread: readonly string[]) => ['outreach-thread', project, ...thread] as const,
  report: (project: string) => ['outreach-report', project] as const,
};
