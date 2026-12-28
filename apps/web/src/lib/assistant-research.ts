import type { ProjectReport } from '@ever-pinler/plugin-sdk';
import { callApi } from './api-server';
import type { BrowserCredential } from './browser-auth';
import { rankLabel, rankEvidencePath, type DashboardRank } from './rank-evidence';
import { auditDate, coverageLabel, type AuditHistoryPage } from './audit-history';
import { operationName, type Run, type Brief } from './models';
import type { ChatReply, ResearchIntent } from './chat-types';

interface Dashboard {
  days: number;
  runCounts: Record<Run['status'], number>;
  organicRanks: DashboardRank[];
  answerCoverage: { engine: string | null; cited: number; citationKnown: number; mentioned: number; mentionKnown: number; noAnswer?: number }[];
}
interface Action {
  title: string;
  priority: string;
  status: string;
  runId: string;
}
interface Watch {
  id: string;
  name: string;
  kind: string;
  capability: string;
}
export class ResearchReadError extends Error {
  constructor(readonly status: number) {
    super('Research is unavailable.');
  }
}
export async function readProject<T>(token: BrowserCredential, project: string, path = ''): Promise<T> {
  const response = await callApi('projects/' + encodeURIComponent(project) + path, token);
  if (!response.ok) throw new ResearchReadError(response.status);
  return response.json();
}
export async function researchReply(
  token: BrowserCredential,
  project: string,
  intent: ResearchIntent,
  term: string
): Promise<ChatReply> {
  const base = '/projects/' + encodeURIComponent(project);
  if (intent === 'newResearch')
    return { text: 'Choose a provider and operation to estimate a new research run.', links: [], form: 'new-research' };
  if (intent === 'topicGaps') {
    const report = await readProject<ProjectReport>(token, project, '/reports/answer-topic-gaps?limit=3&evidenceLimit=1');
    const links = [{ label: 'Open answer topic gaps', path: base + '/reports' }];
    const lines = report.groups.map(group => {
      const sample = group.evidence[0];
      if (sample && sample.citationIndex !== null) {
        const run = encodeURIComponent(sample.runId);
        links.push({ label: group.question + ' · ' + (sample.citationHost ?? 'Citation evidence'),
          path: base + '/runs/' + run + '#run-' + run + '-observation-' + sample.citationIndex });
      }
      return group.question + ' · ' + group.samples + (group.samples === 1 ? ' qualifying sample' : ' qualifying samples');
    });
    const heading = report.totalGroups ? 'Showing ' + lines.length + ' of ' + report.totalGroups +
      ' buyer questions where a complete source list cited a competing site and omitted the project.'
      : 'No recorded buyer question meets the citation-gap criteria.';
    const coverage = report.coverage;
    return { text: [heading, ...lines, 'Samples with no source list · ' + coverage['missing-list'] +
      '\nSamples with a partial source list · ' + coverage['partial-list']].join('\n\n'), links };
  }
  if (intent === 'auditHistory') {
    const history = await readProject<AuditHistoryPage>(token, project, '/audit-history?limit=4');
    const links = [{ label: 'Open site audit history', path: base + '/audit-history' }];
    const lines = history.items.map(audit => {
      const label = auditDate(audit.createdAt) + (audit.scope.startUrl ? ' · ' + audit.scope.startUrl : '');
      links.push({ label, path: base + '/runs/' + encodeURIComponent(audit.id) });
      const findings = audit.findings === null ? 'Findings unavailable' : audit.findings + ' findings';
      const inspected = audit.inspected === null ? 'Page count unavailable' : audit.inspected + ' pages inspected';
      return label + '\n' + [audit.status, coverageLabel[audit.coverage], inspected, findings].join(' · ');
    });
    return { text: lines.length ? lines.join('\n\n') : 'This project has no saved site audits.', links };
  }
  if (intent === 'visibility') {
    const data = await readProject<Dashboard>(token, project, '/dashboard?days=30');
    const parts = [
      `In the past 30 days there were ${data.runCounts.completed} completed research runs, ${data.runCounts.running + data.runCounts.queued} in progress, and ${data.runCounts.failed} failed.`
    ];
    for (const x of data.answerCoverage.slice(0, 4)) {
      parts.push(
        `${x.engine ?? 'Unknown engine'} · Brand cited in ${x.cited} of ${x.citationKnown} samples with known citation coverage. Brand mentioned in ${x.mentioned} of ${x.mentionKnown} samples with a known mention result.` +
          (x.noAnswer ? ` Checks that returned no answer: ${x.noAnswer}.` : '')
      );
    }
    const links = [{ label: 'View visibility dashboard', path: base + '/overview' }];
    for (const x of data.organicRanks.slice(0, 3)) {
      parts.push(x.keyword + ' · ' + rankLabel(x) + '. Ranked in ' + x.rankedSamples + ' of ' + x.samples + ' samples.');
      if (x.latestEvidence) links.push({ label: 'Rank evidence for ' + x.keyword, path: base + '/' + rankEvidencePath(x.latestEvidence) });
    }
    if (!data.answerCoverage.length && !data.organicRanks.length)
      parts.push('No rank or answer coverage has been measured in this window.');
    return { text: parts.join('\n\n'), links };
  }
  if (intent === 'actions') {
    const items = await readProject<Action[]>(token, project, '/actions?limit=8');
    return {
      text: items.length
        ? items.map((x) => x.priority + ' priority · ' + x.status.replaceAll('_', ' ') + ' · ' + x.title).join('\n')
        : 'No recommendations have been recorded for this project.',
      links: [
        { label: 'View action plan', path: base + '/actions' },
        ...items
          .slice(0, 3)
          .map((x) => ({ label: 'Evidence for ' + x.title, path: base + '/runs/' + encodeURIComponent(x.runId) }))
      ]
    };
  }
  if (intent === 'watchlist') {
    const items = await readProject<Watch[]>(token, project, '/watchlist?limit=8');
    return {
      text: items.length
        ? items.map((x) => x.name + ' · ' + operationName(x.capability)).join('\n')
        : 'There are no saved research checks in this project.',
      links: [
        { label: 'Open watchlist', path: base + '/watchlist' },
        { label: 'Set up a research check', path: base + '/research' }
      ],
      commands: items.slice(0, 3).map((x) => ({ kind: 'run-watch', id: x.id, label: 'Run ' + x.name }))
    };
  }
  if (intent === 'briefs') {
    const items = await readProject<Brief[]>(token, project, '/briefs?limit=8');
    return {
      text: items.length
        ? 'Recent research briefs and their evidence are available below.'
        : 'No briefs have been prepared. Open a completed run to prepare its evidence brief.',
      links: items.length
        ? items.map((x) => ({ label: x.title, path: base + '/briefs#brief-' + encodeURIComponent(x.id) }))
        : [{ label: 'View runs', path: base + '/runs' }]
    };
  }
  const runs = await readProject<Run[]>(token, project, '/runs?limit=8');
  if (intent === 'find') {
    const needle = term.toLowerCase();
    const matches = runs
      .flatMap((r) =>
        r.observations.flatMap((o, i) => {
          if (![o.label, String(o.value ?? ''), o.url ?? ''].some((x) => x.toLowerCase().includes(needle))) return [];
          return [
            {
              label: o.label.slice(0, 100) + ' · ' + String(o.value ?? 'Unavailable').slice(0, 180),
              path:
                base + '/runs/' + encodeURIComponent(r.id) + '#run-' + encodeURIComponent(r.id) + '-observation-' + i
            }
          ];
        })
      )
      .slice(0, 8);
    return {
      text: matches.length
        ? 'Matching evidence from the latest ' + runs.length + ' research runs.'
        : 'No matching evidence in the latest ' + runs.length + ' research runs.',
      links: matches.length ? matches : [{ label: 'View research history', path: base + '/runs' }]
    };
  }
  return {
    text: runs.length
      ? 'Most recent research runs. Select a run to inspect its evidence and prepare a brief.'
      : 'This project has no recorded research runs.',
    links: runs.length
      ? runs.map((r) => ({
          label: operationName(r.capability) + ' · ' + r.status + ' · ' + r.createdAt.slice(0, 10),
          path: base + '/runs/' + encodeURIComponent(r.id)
        }))
      : [{ label: 'Start research', path: base + '/research' }],
    commands: runs
      .filter((r) => r.status === 'completed')
      .slice(0, 3)
      .map((r) => ({
        kind: 'prepare-brief',
        id: r.id,
        label: 'Prepare brief · ' + operationName(r.capability) + ' · ' + r.createdAt.slice(0, 10)
      }))
  };
}
