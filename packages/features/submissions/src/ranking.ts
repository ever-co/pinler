// SPDX-License-Identifier: Apache-2.0
import { type DestinationRecommendation, recommendDestinations } from '@ever-pinler/runtime-api-client/api';
import type { RankingGoal } from './labels.ts';

/** The most destinations one answer of the server holds. */
export const rankingPage = 200;

/** Every destination that fits, so the count on the screen is the count of all of them. */
export async function wholeRanking(project: string, goal: RankingGoal, signal: AbortSignal): Promise<DestinationRecommendation[]> {
  const found: DestinationRecommendation[] = [];
  for (;;) {
    const query = { limit: rankingPage, offset: found.length, goal };
    const page = await recommendDestinations({ path: { id: project }, query, signal });
    found.push(...page);
    if (page.length < rankingPage) return found;
  }
}
