import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, notInArray, sql } from 'drizzle-orm';
import { checkEligibility, destinationKinds, effectiveAutomation, githubRepository, isStale, loadDestinations, type Playbook }
  from '@ever-pinler/destinations';
import { citationWindowDays, citedSites } from './cited-sites.js';
import { siteMetrics, type SiteMetrics } from './destination-metrics.js';
import { ResearchDatabase } from './database.js';
import { ProductProfilesService, type ProductProfile } from './product-profiles.service.js';
import { ResearchService, type Page } from './research.service.js';
import { closedSubmissionStates, submissionEvents, submissions, type SubmissionState } from './schema.js';

const replaceableStates: SubmissionState[] = ['declined', 'removed'];
const replacementCount = 3;
const reached: Record<string, SubmissionState[]> = {
  sent: ['sent', 'accepted', 'listed'], accepted: ['accepted', 'listed'], listed: ['listed'],
};
function bareHost(value: string) {
  return value.toLowerCase().replace(/^www\./, '');
}

// The product's own sites and their subdomains are never a place to list it.
function ownedBy(site: string, owned: string[]) {
  return owned.some(host => site === host || site.endsWith('.' + host));
}

// A list on GitHub shares its host with every other repository, so only a destination with a site of its own matches citations.
function ownSite(playbook: Playbook) {
  const host = bareHost(new URL(playbook.url).hostname);
  if (host === 'github.com') return null;
  return host;
}

function reviewDays(days: number) {
  if (days === 0) return 'the day';
  if (days === 1) return 'one day';
  return days + ' days';
}

function timesCited(count: number) {
  if (count === 1) return 'once';
  return count + ' times';
}
function repositoryKey(url: string | null | undefined) {
  const repository = githubRepository(url ?? null);
  if (!repository) return null;
  return (repository.owner + '/' + repository.repo).toLowerCase();
}

// Every repository a playbook stands for: where entries go, where issues go, and the page people read.
function catalogRepositories(catalog: Playbook[]) {
  const names = new Set<string>();
  for (const playbook of catalog) {
    if (playbook.target) names.add(playbook.target.repository.toLowerCase());
    if (playbook.issue) names.add(playbook.issue.repository.toLowerCase());
    const page = repositoryKey(playbook.url);
    if (page) names.add(page);
  }
  return names;
}

type LinkedList = { repository: string; url: string; linkedFrom: { id: string; name: string }[] };

function byLinks(a: LinkedList, b: LinkedList) {
  return b.linkedFrom.length - a.linkedFrom.length || a.repository.localeCompare(b.repository);
}

export const rankingGoals = ['fit', 'authority', 'reach'] as const;
export type RankingGoal = typeof rankingGoals[number];

export function goalFrom(value?: string): RankingGoal {
  if (value === undefined) return 'fit';
  const goal = rankingGoals.find(item => item === value);
  if (!goal) throw new BadRequestException('Unknown ranking goal. Use fit, authority or reach.');
  return goal;
}

interface Ranked {
  score: number;
  destination: { name: string };
  siteMetrics: SiteMetrics | null;
}

function goalFigure(item: Ranked, goal: RankingGoal) {
  if (goal === 'authority') return item.siteMetrics?.referringDomains?.value ?? null;
  if (goal === 'reach') return item.siteMetrics?.monthlyVisits?.value ?? null;
  return null;
}

function byFit(a: Ranked, b: Ranked) {
  return b.score - a.score || a.destination.name.localeCompare(b.destination.name);
}

// Measured sites lead by the goal's figure. An unmeasured site is never given a guessed figure, so it keeps its fit order behind them.
function byGoal(goal: RankingGoal) {
  return (a: Ranked, b: Ranked) => {
    const first = goalFigure(a, goal);
    const second = goalFigure(b, goal);
    if (first !== null && second === null) return -1;
    if (first === null && second !== null) return 1;
    const bothMeasured = first !== null && second !== null;
    if (bothMeasured && first !== second) return second - first;
    return byFit(a, b);
  };
}

// Shown as facts with the day they were read. They do not change the score; only a goal the person picks orders by them.
function measurementOf(playbook: Playbook, measured: Map<string, SiteMetrics>) {
  const site = ownSite(playbook);
  if (!site) return null;
  const readings = measured.get(site) ?? { referringDomains: null, monthlyVisits: null };
  return { site, ...readings };
}
const words = (values: string[]) => new Set(values.flatMap(value => value.toLowerCase().split(/[^a-z0-9]+/)).filter(word => word.length > 2));

export function summary(playbook: Playbook, now = new Date()) {
  return {
    id: playbook.id, name: playbook.name, kind: playbook.kind, url: playbook.url, description: playbook.description ?? null,
    topics: playbook.topics, accepts: playbook.accepts, method: playbook.method, automation: effectiveAutomation(playbook, now),
    cost: playbook.cost, verifiedAt: playbook.verifiedAt, stale: isStale(playbook, now), throughput: playbook.throughput ?? null,
    generatedText: playbook.policy.generatedText,
    review: playbook.review ?? null,
  };
}

// The registry trusts the GitHub login that owns the server, so the person's agent publishes it, never Pinler.
function sendingReason(method: Playbook['method'], automation: string) {
  if (method === 'registry-api') return 'Pinler prepares the entry and your agent publishes it with your own GitHub login.';
  if (automation === 'automatic') return 'Pinler can send the entry after you approve it.';
  return 'Pinler prepares the entry and you send it.';
}

@Injectable()
export class DestinationsService {
  private readonly catalog = loadDestinations();
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(ResearchService) private readonly research: ResearchService) {}

  playbook(id: string) {
    const playbook = this.catalog.find(item => item.id === id);
    if (!playbook) throw new NotFoundException('Destination was not found.');
    return playbook;
  }

  search(page: Page, query?: string, kind?: string) {
    if (kind !== undefined && !(destinationKinds as readonly string[]).includes(kind)) throw new BadRequestException('Unknown destination kind.');
    if (query !== undefined && query.length > 120) throw new BadRequestException('Search text is limited to 120 characters.');
    const needle = query?.trim().toLowerCase() ?? '';
    return this.catalog.filter(playbook => !kind || playbook.kind === kind)
      .filter(playbook => !needle || [playbook.id, playbook.name, playbook.description ?? '', ...playbook.topics]
        .some(value => value.toLowerCase().includes(needle)))
      .sort((a, b) => a.name.localeCompare(b.name)).slice(page.offset, page.offset + page.limit).map(playbook => summary(playbook));
  }

  read(id: string) {
    const playbook = this.playbook(id);
    return { ...summary(playbook), playbook };
  }

  // Ranks by a working route and fit, never by popularity alone. Every score comes with the reasons behind it.
  async recommend(tenant: string, projectId: string, page: Page, goal: RankingGoal = 'fit') {
    const ranked = await this.ranked(tenant, projectId, goal);
    return ranked.slice(page.offset, page.offset + page.limit);
  }

  private async ranked(tenant: string, projectId: string, goal: RankingGoal = 'fit') {
    const profile = await this.profiles.read(tenant, projectId);
    const rows = await this.storage.db.select({ destinationId: submissions.destinationId, state: submissions.state, id: submissions.id })
      .from(submissions).where(and(eq(submissions.projectId, projectId), notInArray(submissions.state, [...closedSubmissionStates])));
    const open = new Map(rows.map(row => [row.destinationId, row]));
    const cited = await citedSites(this.storage.db, projectId);
    const now = new Date();
    const fitting = this.catalog.filter(playbook => playbook.accepts.includes(profile.kind as Playbook['accepts'][number]))
      .filter(playbook => effectiveAutomation(playbook, now) !== 'closed');
    const sites = new Set(fitting.map(ownSite).filter(site => site !== null));
    const measured = await siteMetrics(this.storage.db, projectId, sites);
    return fitting.map(playbook => ({ ...this.assess(playbook, profile, open, cited, now), siteMetrics: measurementOf(playbook, measured) }))
      .sort(byGoal(goal));
  }

  // A removed or declined entry leaves a slot open. The next destinations come from the same ranking, those of the same kind
  // first, leaving out every destination the project already has an entry for, does not qualify for or cannot use yet.
  async replacements(tenant: string, projectId: string, submissionId: string) {
    const ranked = await this.ranked(tenant, projectId);
    const rows = await this.storage.db.select({ id: submissions.id, destinationId: submissions.destinationId, state: submissions.state })
      .from(submissions).where(eq(submissions.projectId, projectId));
    const replaced = rows.find(row => row.id === submissionId);
    if (!replaced) throw new NotFoundException('Submission was not found.');
    if (!replaceableStates.includes(replaced.state)) throw new ConflictException('Only a removed or declined entry has replacements.');
    const used = new Set(rows.map(row => row.destinationId));
    const kind = this.catalog.find(item => item.id === replaced.destinationId)?.kind;
    const ready = ranked.filter(item => !used.has(item.destination.id))
      .filter(item => item.eligibility.eligible)
      .filter(item => !item.blockedBy.length);
    const sameKind = ready.filter(item => item.destination.kind === kind);
    const otherKinds = ready.filter(item => item.destination.kind !== kind);
    return [...sameKind, ...otherKinds].slice(0, replacementCount);
  }

  // Sites the project's answers cite that no playbook covers yet. The person reviews one before proposing it for the catalog.
  async candidates(tenant: string, projectId: string, page: Page) {
    const project = await this.research.project(tenant, projectId);
    const profile = await this.profiles.find(tenant, projectId);
    const owned = [bareHost(project.domain)];
    if (profile?.websiteUrl) owned.push(bareHost(new URL(profile.websiteUrl).hostname));
    const known = new Set(this.catalog.map(ownSite));
    const candidate = (site: string) => {
      const listed = known.has(site);
      const product = ownedBy(site, owned);
      return site !== 'github.com' && !listed && !product;
    };
    const cited = await citedSites(this.storage.db, projectId);
    return [...cited].map(([site, citations]) => ({ site, citations })).filter(item => candidate(item.site))
      .sort((a, b) => b.citations - a.citations || a.site.localeCompare(b.site))
      .slice(page.offset, page.offset + page.limit);
  }

  // Lists that the lists this project prepared entries for link to, read from each entry's newest preparation. The person
  // reviews one before proposing it for the catalog; nothing is read from GitHub for this.
  async linkedLists(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const profile = await this.profiles.find(tenant, projectId);
    const rows = await this.storage.db.select({ submissionId: submissionEvents.submissionId, destinationId: submissions.destinationId,
      detail: submissionEvents.detail }).from(submissionEvents)
      .innerJoin(submissions, eq(submissions.id, submissionEvents.submissionId))
      .where(and(eq(submissions.projectId, projectId), sql`${submissionEvents.detail} -> 'linkedLists' is not null`))
      .orderBy(desc(submissionEvents.createdAt), desc(submissionEvents.id));
    const known = catalogRepositories(this.catalog);
    const product = repositoryKey(profile?.repositoryUrl);
    const read = new Set<string>();
    const found = new Map<string, LinkedList>();
    for (const row of rows) {
      if (read.has(row.submissionId)) continue;
      read.add(row.submissionId);
      const source = this.catalog.find(item => item.id === row.destinationId);
      if (!source) continue;
      const repositories = (row.detail as { linkedLists?: string[] }).linkedLists ?? [];
      for (const repository of repositories) {
        const key = repository.toLowerCase();
        if (known.has(key) || key === product) continue;
        const list = found.get(key) ?? { repository, url: 'https://github.com/' + repository, linkedFrom: [] };
        found.set(key, list);
        const counted = list.linkedFrom.some(item => item.id === source.id);
        if (!counted) list.linkedFrom.push({ id: source.id, name: source.name });
      }
    }
    return [...found.values()].sort(byLinks).slice(page.offset, page.offset + page.limit);
  }

  private assess(playbook: Playbook, profile: ProductProfile, open: Map<string, { state: SubmissionState; id: string }>,
    cited: Map<string, number>, now: Date) {
    const reasons: string[] = [];
    let score = 10;
    const interests = words([...profile.categories, profile.kind, profile.summary]);
    const shared = playbook.topics.filter(topic => [...words([topic])].some(word => interests.has(word)));
    if (shared.length) {
      score += 10 * shared.length;
      reasons.push('Covers ' + shared.join(', ') + '.');
    }
    const throughput = playbook.throughput;
    if (throughput && throughput.mergedPullRequests90d > 0) {
      score += Math.min(30, Math.round(Math.log2(throughput.mergedPullRequests90d + 1) * 4));
      reasons.push('Merged ' + throughput.mergedPullRequests90d + ' outside pull requests in the 90 days to ' + throughput.measuredAt + '.');
    }
    if (throughput && throughput.mergedPullRequests90d === 0) {
      score -= 25;
      reasons.push('Merged no outside pull requests in the 90 days to ' + throughput.measuredAt + '.');
    }
    // A site the project's AI answers already cite is where a listing can be seen by those answers.
    const site = ownSite(playbook);
    let citations = 0;
    if (site) citations = cited.get(site) ?? 0;
    if (citations > 0) {
      score += Math.min(20, Math.round(Math.log2(citations + 1) * 5));
      reasons.push('AI answers in this project cited ' + site + ' ' + timesCited(citations) + ' in the last ' + citationWindowDays + ' days.');
    }
    const review = playbook.review;
    if (review) reasons.push('Says it reviews entries within ' + reviewDays(review.days) + ' (read ' + review.readAt + ').');
    const automation = effectiveAutomation(playbook, now);
    if (automation === 'automatic') score += 8;
    reasons.push(sendingReason(playbook.method, automation));
    if (isStale(playbook, now)) score -= 5;
    const eligibility = checkEligibility(playbook, { repository: profile.facts, openSource: profile.openSource }, now);
    if (eligibility.eligible && !eligibility.unknown.length) reasons.push('Your product meets its published requirements.');
    if (!eligibility.eligible) score -= 40;
    const blockedBy = playbook.requires.filter(requirement => {
      const state = open.get(requirement.destination)?.state;
      return !state || !reached[requirement.state]!.includes(state);
    }).map(requirement => ({ destinationId: requirement.destination, state: requirement.state,
      name: this.catalog.find(item => item.id === requirement.destination)?.name ?? requirement.destination }));
    for (const item of blockedBy) reasons.push('Needs a ' + item.state + ' entry on ' + item.name + ' first.');
    if (blockedBy.length) score -= 10;
    const submission = open.get(playbook.id) ?? null;
    return { destination: summary(playbook, now), score, reasons, eligibility, blockedBy,
      submission: submission ? { id: submission.id, state: submission.state } : null };
  }
}
