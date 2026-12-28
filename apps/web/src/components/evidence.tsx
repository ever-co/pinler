'use client';
import { useState } from 'react';
import { ArrowDownToLine } from 'lucide-react';
import { useFragmentTarget } from './fragment-target';
import type { Brief, Observation, Recommendation, Run } from '../lib/models';
import { downloadFile, observationCsv } from '../lib/export';
import { Source } from './shared';
import { KeywordRankWatch } from './keyword-rank-watch';
import styles from './evidence.module.css';
import { IndexedMarketReading, marketObservationLabel } from './indexed-market-reading';

const citationDescriptions = new Map([
  ['provider-span', 'The recorded annotation marks this passage.'],
  ['provider-block', 'The supplier linked this source to the quoted answer text.'],
  ['provider-marker', 'The answer identifies this source with a numbered reference.'],
  ['markdown-link', 'The answer links to this URL in the passage below.'],
  ['source-list', 'The source list includes this URL. No passage was identified.']
]);

function CitationExplanation({ observation }: { observation: Observation }) {
  const d = observation.details;
  const relationship =
    d?.relationship === 'project' || d?.owned === true
      ? 'Project source'
      : d?.relationship === 'competing'
        ? 'Competing source'
        : 'Unclassified source';
  const passageType = d?.attachment;
  const recordedPassages = Array.isArray(d?.passages) ? d.passages : [];
  const referenceNumber: unknown = recordedPassages[0]?.referenceNumber;
  const description =
    passageType === 'provider-marker' && typeof referenceNumber === 'number' && Number.isSafeInteger(referenceNumber) && referenceNumber > 0
      ? 'The answer identifies this page as source ' + referenceNumber + '.'
      : (typeof passageType === 'string' && citationDescriptions.get(passageType)) ||
        'This saved citation has no recorded passage evidence.';
  const passages = recordedPassages.flatMap((p: unknown) =>
    p && typeof p === 'object' && 'quote' in p && typeof p.quote === 'string' && p.quote ? [p.quote] : []
  );
  return (
    <div className={styles.citation}>
      <p>
        <strong>{relationship}</strong>
        {typeof d?.matchedDomain === 'string' && <> · {d.matchedDomain}</>}
      </p>
      <p>{description}</p>
      {passages.map((quote, i) => (
        <blockquote key={i}>{quote}</blockquote>
      ))}
      {typeof d?.passageCount === 'number' && d.passageCount > passages.length && (
        <p>
          Showing {passages.length} of {d.passageCount} matching passages.
        </p>
      )}
      {observation.value && observation.value !== observation.url && (
        <p>Source excerpt · {observation.value}</p>
      )}
    </div>
  );
}

export function Evidence({
  observations,
  recommendations,
  prefix,
  source
}: {
  observations: Observation[];
  recommendations: Recommendation[];
  prefix: string;
  source?: { projectId: string; runId: string };
}) {
  const [kind, setKind] = useState('');
  const [watchIndex, setWatchIndex] = useState<number | null>(null);
  useFragmentTarget(prefix, observations);
  const kinds = new Map(observations.flatMap(o => typeof o?.kind === 'string' ? [[o.kind, marketObservationLabel(o) ?? o.kind] as const] : []));
  const indexedMarket = observations.some(o => !!o && marketObservationLabel(o) !== undefined);
  return (
    <div className="evidence">
      <section className="panel">
        <div className="panel-title">
          <h2>Recommendations</h2>
          <span className="counter">{recommendations.length}</span>
        </div>
        {recommendations.length ? (
          <ol className="recommendations">
            {recommendations.map((rec, index) => (
              <li key={rec.title + '-' + index}>
                <h3>{rec.title}</h3>
                <p>{rec.reason}</p>
                {rec.evidence.length > 0 && (
                  <div className="evidence-links">
                    {[...new Set(rec.evidence)]
                      .filter((i) => observations[i])
                      .map((i) => (
                        <a href={'#' + prefix + i} onClick={() => setKind('')} key={i}>
                          Evidence {i + 1}
                        </a>
                      ))}
                  </div>
                )}
              </li>
            ))}
          </ol>
        ) : (
          <p className="muted">No recommendations recorded.</p>
        )}
      </section>
      <section className="panel">
        <div className="panel-title">
          <h2>Observations</h2>
          <span className="counter">{observations.length}</span>
        </div>
        {indexedMarket && <p className="muted">These figures describe the supplier’s answer index. An omitted domain or month has no reported count.</p>}
        {kinds.size > 1 && (
          <label className="filter-label">
            Filter by type
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              <option value="">All types</option>
              {[...kinds].map(([id, label]) => (
                <option key={id} value={id}>{label}</option>
              ))}
            </select>
          </label>
        )}
        {observations.length === 0 && <p className="muted">No observations recorded.</p>}
        <ol className="observations">
          {observations.map((o, i) =>
            o && typeof o.kind === 'string' && (!kind || o.kind === kind) ? (
              <li key={prefix + i} id={prefix + i} tabIndex={-1}>
                <div className="obs-index">{i + 1}</div>
                <div className="obs-content">
                  <div className="obs-header">
                    <h3>{typeof o.label === 'string' && o.label.trim() ? o.label : 'Unlabeled observation'}</h3>
                    <span className="kind">{marketObservationLabel(o) ?? o.kind}</span>
                  </div>
                  {o.kind === 'citation' ? (
                    <CitationExplanation observation={o} />
                  ) : marketObservationLabel(o) ? (
                    <IndexedMarketReading observation={o} />
                  ) : (
                    <p className="obs-value">{(o.kind === 'keyword' || o.kind === 'keyword-suggestion') &&
                      'Search volume · '}{o.value == null ? 'Unavailable' : String(o.value)}</p>
                  )}
                  <Source raw={o.url} />
                  {o.details && Object.keys(o.details).length > 0 && (
                    <details>
                      <summary>Observation details</summary>
                      <pre>{JSON.stringify(o.details, null, 2)}</pre>
                    </details>
                  )}
                  {source && (o.kind === 'keyword' || o.kind === 'keyword-suggestion') &&
                    typeof o.label === 'string' && o.label.trim() && <>
                      <button type="button" className="quiet" aria-expanded={watchIndex === i}
                        onClick={() => setWatchIndex(watchIndex === i ? null : i)}>
                        {watchIndex === i ? 'Cancel rank watch' : 'Track keyword'}
                      </button>
                      {watchIndex === i && <KeywordRankWatch key={prefix + i} {...source} index={i} />}
                    </>}
                </div>
              </li>
            ) : null
          )}
        </ol>
      </section>
    </div>
  );
}

export function ExportBrief({ brief }: { brief: Brief }) {
  function download() {
    downloadFile('research-brief-' + brief.id + '.json', JSON.stringify(brief, null, 2), 'application/json');
  }
  return (
    <button className="quiet" onClick={download}>
      <ArrowDownToLine aria-hidden="true" />
      Download JSON
    </button>
  );
}

export function ExportObservations({ run }: { run: Run }) {
  return (
    <button
      onClick={() =>
        downloadFile(
          'research-observations-' + run.id + '.csv',
          observationCsv(run),
          'text/csv;charset=utf-8'
        )
      }
    >
      <ArrowDownToLine aria-hidden="true" />
      Download evidence CSV
    </button>
  );
}
