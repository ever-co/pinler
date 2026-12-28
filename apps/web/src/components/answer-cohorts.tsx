'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useRouter, useSearchParams } from 'next/navigation';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import { recentWindows, validateWindows, windowKeys, type Windows, type CohortReport } from '../lib/answer-cohorts';
import { groupKey, PromptGroup, WindowTotal } from './cohort-results';
import { SavedReport, SaveReportView } from './save-report-view';
import type { SavedView } from '../lib/saved-views';
import { Empty, ErrorMessage } from './shared';
import styles from './answer-cohorts.module.css';

const pageSize = 10;

function WindowPicker({ windows, onApply }: { windows: Windows; onApply: (dates: Windows) => void }) {
  const [draft, setDraft] = useState(windows);
  const [error, setError] = useState<string>();
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const message = validateWindows(draft);
    setError(message);
    if (!message) onApply(draft);
  }
  return (
    <form className={'panel ' + styles.filters} onSubmit={submit}>
      <div>
        <h2>Observation windows</h2>
        <p>Compare the same prompt and research settings across two periods. Dates include both ends in UTC.</p>
      </div>
      <div className={styles.windows}>
        {(['baseline', 'current'] as const).map((period) => (
          <fieldset key={period}>
            <legend>{period === 'baseline' ? 'Baseline window' : 'Current window'}</legend>
            <div>
              {(['From', 'To'] as const).map((boundary) => {
                const key = (period + boundary) as keyof Windows;
                return (
                  <label key={key}>
                    {boundary}
                    <input
                      type="date"
                      required
                      value={draft[key]}
                      aria-label={period + ' ' + boundary.toLowerCase()}
                      onChange={(event) => {
                        setDraft({ ...draft, [key]: event.target.value });
                        setError(undefined);
                      }}
                    />
                  </label>
                );
              })}
            </div>
          </fieldset>
        ))}
      </div>
      {error && (
        <p className="notice error" role="alert">
          {error}
        </p>
      )}
      <button type="submit" className="primary">
        Compare windows
      </button>
    </form>
  );
}

export function AnswerCohorts({ projectId, base }: { projectId: string; base: string }) {
  return (
    <SavedReport projectId={projectId} base={base} report="answer-cohorts">
      {(view) => <CohortWorkspace key={view?.id ?? 'new'} base={base} projectId={projectId} view={view} />}
    </SavedReport>
  );
}

function CohortWorkspace({ projectId, base, view }: { projectId: string; base: string; view?: SavedView }) {
  const router = useRouter();
  const params = useSearchParams();
  const [defaults] = useState(recentWindows);
  const windows = { ...defaults };
  for (const key of windowKeys) windows[key] = params.get(key) ?? String(view?.filters[key] ?? defaults[key]);
  const requestedOffset = Number(
    params.get('offset') ?? (params.has('baselineFrom') ? 0 : (view?.filters.offset ?? 0))
  );
  const offset = Number.isSafeInteger(requestedOffset) && requestedOffset >= 0 ? requestedOffset : 0;
  const dates = new URLSearchParams(windows).toString();
  const path = base + '/answer-cohorts?' + (view ? 'view=' + encodeURIComponent(view.id) + '&' : '');
  const invalid = validateWindows(windows);
  const apiPath =
    'projects/' +
    encodeURIComponent(projectId) +
    '/answer-cohorts?' +
    dates +
    '&limit=' +
    pageSize +
    '&offset=' +
    offset;
  const result = useQuery({
    queryKey: ['answer-cohorts', projectId, dates, offset],
    queryFn: ({ signal }) => research<CohortReport>(apiPath, 'GET', undefined, undefined, signal),
    enabled: !invalid
  });
  const data = result.data;
  return (
    <>
      <WindowPicker
        key={dates}
        windows={windows}
        onApply={(next) => router.push(path + new URLSearchParams(next), { scroll: false })}
      />
      {!invalid && (
        <SaveReportView
          projectId={projectId}
          base={base}
          report="answer-cohorts"
          filters={{ ...windows, ...(offset ? { offset } : {}) }}
          view={view}
        />
      )}
      {invalid ? (
        <p className="notice error" role="alert">
          {invalid}
        </p>
      ) : (
        <>
          <ErrorMessage error={result.error} />
          {result.isError && (
            <div>
              <button type="button" onClick={() => result.refetch()}>
                Retry comparison
              </button>
            </div>
          )}
          {result.isLoading && <p role="status">Loading answer observations…</p>}
          {data &&
            (data.totalGroups === 0 ? (
              <Empty title="No answer samples in either window">
                <p>Choose dates with completed answer research, or open New research to record an observation.</p>
              </Empty>
            ) : (
              <>
                <section className={'panel ' + styles.summary}>
                  <div>
                    <h2>Samples across both windows</h2>
                    <p>
                      Window totals include every prompt. Ratios show positive observations out of known answers for
                      each signal.
                    </p>
                  </div>
                  <div className={styles.periods}>
                    <WindowTotal label="Baseline" stats={data.baseline} />
                    <WindowTotal label="Current" stats={data.current} />
                  </div>
                </section>
                <section className={'panel ' + styles.breakdown}>
                  <div>
                    <h2>Prompt comparison</h2>
                    <p>
                      <strong>
                        {data.comparableGroups} of {data.totalGroups}
                      </strong>{' '}
                      prompt groups have matching settings and samples in both windows.
                    </p>
                    <p>
                      Counts show positive / known. Change is in percentage points (pp).{' '}
                      <a href="https://docs.pinler.com/answer-cohorts/">Reading the comparison</a>
                    </p>
                  </div>
                  {!data.comparableGroups && (
                    <p className={styles.note}>
                      No comparable prompt groups. Check each group's settings and which window has observations.
                    </p>
                  )}
                  {data.groups.map((group) => (
                    <PromptGroup key={dates + groupKey(group)} group={group} base={base} apiPath={apiPath} />
                  ))}
                  {!data.groups.length && (
                    <p>
                      This page has no groups. <Link href={path + dates}>Return to the first page</Link>
                    </p>
                  )}
                  {data.totalGroups > pageSize && (
                    <nav className={styles.pager} aria-label="Prompt group pages">
                      {offset > 0 && (
                        <Link href={path + dates + '&offset=' + Math.max(0, offset - pageSize)} scroll={false}>
                          Previous groups
                        </Link>
                      )}
                      {data.groups.length > 0 && (
                        <span>
                          {offset + 1}–{offset + data.groups.length} of {data.totalGroups}
                        </span>
                      )}
                      {offset + pageSize < data.totalGroups && (
                        <Link href={path + dates + '&offset=' + (offset + pageSize)} scroll={false}>
                          Next groups
                        </Link>
                      )}
                    </nav>
                  )}
                </section>
              </>
            ))}
        </>
      )}
    </>
  );
}
