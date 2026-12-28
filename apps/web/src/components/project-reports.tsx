'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useQuery } from '@tanstack/react-query';
import type { CitationBucket, ProjectReport, ReportDefinition, ReportGroup } from '@ever-pinler/plugin-sdk';
import { research } from '../lib/client';
import { displayTime } from '../lib/models';
import { ErrorMessage } from './shared';
import styles from './project-reports.module.css';

import { citationLabels } from '../lib/citation-labels';

const groupSize = 20, evidenceSize = 3;

function Examples({ projectId, reportId, group }: { projectId: string; reportId: string; group: ReportGroup }) {
  const [offset, setOffset] = useState(0);
  const extra = useQuery({
    queryKey: ['report-evidence', projectId, reportId, group.key, offset],
    queryFn: ({ signal }) => research<ProjectReport>(
      'projects/' + projectId + '/reports/' + reportId + '?group=' + group.key +
      '&evidenceLimit=' + evidenceSize + '&evidenceOffset=' + offset, 'GET', undefined, undefined, signal),
    enabled: offset > 0
  });
  const records = offset ? extra.data?.groups[0]?.evidence : group.evidence;
  return (
    <article className={styles.topic}>
      <h3>{group.question}</h3>
      <p className="muted">{group.engine && <>{group.engine} · </>}{group.samples} eligible {group.samples === 1 ? 'sample' : 'samples'}</p>
      <ErrorMessage error={extra.error} />
      {offset > 0 && extra.isPending && <p role="status">Loading evidence…</p>}
      <ul className={styles.evidence}>
        {records?.map(row => {
          const base = '/projects/' + projectId + '/runs/' + row.runId + '#run-' + row.runId + '-observation-';
          return (
            <li key={row.runId + '/' + row.answerIndex}>
              <span>{row.engine ?? 'Unreported engine'} · <time dateTime={row.recordedAt}>{displayTime(row.recordedAt)}</time></span>
              <div>
                <Link href={base + row.answerIndex}>Answer evidence</Link>
                {row.coverageIndex !== null && <Link href={base + row.coverageIndex}>Source coverage</Link>}
                {row.citationIndex !== null && <Link href={base + row.citationIndex}>Citation from {row.citationHost}</Link>}
              </div>
            </li>
          );
        })}
      </ul>
      {group.samples > evidenceSize && (
        <div className="pager" aria-label={'Evidence for ' + group.question}>
          <button disabled={!offset} onClick={() => setOffset(offset - evidenceSize)}>Previous evidence</button>
          <span>{offset + 1}–{Math.min(offset + evidenceSize, group.samples)} of {group.samples}</span>
          <button disabled={offset + evidenceSize >= group.samples} onClick={() => setOffset(offset + evidenceSize)}>Next evidence</button>
        </div>
      )}
    </article>
  );
}

function Report({ projectId, definition }: { projectId: string; definition: ReportDefinition }) {
  const [offset, setOffset] = useState(0);
  const report = useQuery({
    queryKey: ['project-report', projectId, definition.id, offset],
    queryFn: ({ signal }) => research<ProjectReport>('projects/' + projectId + '/reports/' + definition.id +
      '?limit=' + groupSize + '&offset=' + offset + '&evidenceLimit=' + evidenceSize, 'GET', undefined, undefined, signal)
  });
  return (
    <section className="panel">
      <h2>{definition.title}</h2>
      <p>{definition.description}</p>
      <ErrorMessage error={report.error} />
      {report.isPending && <p role="status">Loading report…</p>}
      {report.data && <>
        <details className={styles.coverage}>
          <summary>Coverage across observed questions</summary>
          <dl>{Object.entries(citationLabels).map(([key, label]) => <div key={key}>
            <dt>{label}</dt><dd>{report.data.coverage[key as CitationBucket]}</dd>
          </div>)}</dl>
          <p className="muted">Counts include all stored samples with an observed question. Replayed imports count once.</p>
        </details>
        {!report.data.totalGroups && <p>No observed questions meet this report’s evidence requirements.</p>}
        {report.data.groups.map(group => <Examples key={group.key} projectId={projectId} reportId={definition.id} group={group} />)}
        {report.data.totalGroups > groupSize && <div className="pager">
          <button disabled={!offset} onClick={() => setOffset(offset - groupSize)}>Previous topics</button>
          <span>{offset + 1}–{Math.min(offset + groupSize, report.data.totalGroups)} of {report.data.totalGroups}</span>
          <button disabled={offset + groupSize >= report.data.totalGroups} onClick={() => setOffset(offset + groupSize)}>Next topics</button>
        </div>}
      </>}
    </section>
  );
}
export function ProjectReports({ projectId }: { projectId: string }) {
  const [selected, setSelected] = useState('answer-topic-gaps');
  const catalog = useQuery({
    queryKey: ['report-definitions', projectId],
    queryFn: async ({ signal }) => {
      const definitions: ReportDefinition[] = [];
      for (let offset = 0; ; offset += 100) {
        const page = await research<{ reports: ReportDefinition[]; total: number }>(
          'projects/' + projectId + '/reports?limit=100&offset=' + offset, 'GET', undefined, undefined, signal);
        definitions.push(...page.reports);
        if (!page.reports.length || definitions.length >= page.total) return definitions;
      }
    }
  });
  const definition = catalog.data?.find(item => item.id === selected);
  return <>
    <Link href={'/projects/' + projectId + '/agency-reports'}>Agency reports and sharing</Link>
    <ErrorMessage error={catalog.error} />
    {catalog.isPending && <p role="status">Loading report catalog…</p>}
    {catalog.data && catalog.data.length > 1 && <label className={styles.select}>Report
      <select value={selected} onChange={event => setSelected(event.target.value)}>
        {catalog.data.map(item => <option key={item.id} value={item.id}>{item.title}</option>)}
      </select>
    </label>}
    {definition && <Report key={definition.id} projectId={projectId} definition={definition} />}
  </>;
}
