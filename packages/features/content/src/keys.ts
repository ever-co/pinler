// SPDX-License-Identifier: Apache-2.0
/** The names under which this section keeps what it read, so one change marks everything it touched as old. */
export const keys = {
  settings: (project: string) => ['content-settings', project] as const,
  suggested: (project: string) => ['content-suggested', project] as const,
  queue: (project: string) => ['content-queue', project] as const,
  /** Every list of articles. A headline that stopped being written left one behind. */
  articles: (project: string) => ['content-articles', project] as const,
  article: (project: string, article: string) => ['content-article', project, article] as const,
  /** A new version makes a new list, so the one on the screen is never short of it. */
  versions: (project: string, article: string, revision: number) => ['content-article-versions', project, article, revision] as const,
  /** What one attempt of a model at the article of a headline uses. */
  writingPrice: (project: string, headline: string, writer: string) => ['content-writing-price', project, headline, writer] as const,
  brief: (project: string, headline: string) => ['content-brief', project, headline] as const,
};
