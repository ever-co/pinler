'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import {
  chunks, fieldTags, pageFieldTypes, pageRowsPerRequest, pageSetFacts, pageSetPath, pageSetsPath, rowCells, rowsFromTable,
  type MakePagesResult, type PageField, type PageFieldType, type PagePreview, type PageRow, type PageRowsResult,
  type PageFieldInput, type PageSet, type PageSetDraft, type PageSetInput,
} from '../lib/page-sets';
import { Checks } from './content-articles';
import { Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

const rowsPerScreen = 50;
const typeLabels: Record<PageFieldType, string> = { text: 'Text', number: 'Number', url: 'Web address', list: 'List' };

function usePageSetRefresh(projectId: string) {
  const client = useQueryClient();
  return () => Promise.all(['content-page-sets', 'content-page-rows', 'content-articles', 'content-queue']
    .map(key => client.invalidateQueries({ queryKey: [key, projectId] })));
}

function blankField(): PageField {
  return { name: '', label: '', type: 'text', required: false };
}

function FieldsEditor({ fields, onChange }: { fields: PageField[]; onChange: (fields: PageField[]) => void }) {
  const change = (index: number, changes: Partial<PageField>) =>
    onChange(fields.map((field, at) => {
      if (at !== index) return field;
      return { ...field, ...changes };
    }));
  return (
    <fieldset className={styles.fields}>
      <legend>Fields <span className="optional">Templates name them, as {'{{city}}'}. The label is the column title.</span></legend>
      {fields.map((field, index) => (
        <div className={styles.field} key={index}>
          <label>Name
            <input required maxLength={40} pattern="[a-z][a-z0-9_]*" value={field.name} placeholder="city"
              onChange={event => change(index, { name: event.currentTarget.value })} />
          </label>
          <label>Label
            <input maxLength={80} value={field.label} placeholder="City"
              onChange={event => change(index, { label: event.currentTarget.value })} />
          </label>
          <label>Type
            <select value={field.type} onChange={event => change(index, { type: event.currentTarget.value as PageFieldType })}>
              {pageFieldTypes.map(type => <option key={type} value={type}>{typeLabels[type]}</option>)}
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={field.required}
              onChange={event => change(index, { required: event.currentTarget.checked })} />Required
          </label>
          {fields.length > 1 && (
            <button type="button" className="text-button" onClick={() => onChange(fields.filter((_, at) => at !== index))}>
              Remove {field.name || 'field'}
            </button>
          )}
        </div>
      ))}
      {fields.length < 20 && (
        <div className="actions">
          <button type="button" className="text-button" onClick={() => onChange([...fields, blankField()])}>Add a field</button>
        </div>
      )}
    </fieldset>
  );
}

function sentFields(fields: PageField[]): PageFieldInput[] {
  return fields.map(field => {
    const label = field.label.trim();
    if (!label) return { name: field.name.trim(), type: field.type, required: field.required };
    return { name: field.name.trim(), label, type: field.type, required: field.required };
  });
}

function PageSetForm({ initial, pending, submitLabel, onSubmit, onCancel }: {
  initial: PageSetDraft; pending: boolean; submitLabel: string; onSubmit: (input: PageSetInput) => void; onCancel: () => void;
}) {
  const [fields, setFields] = useState<PageField[]>(initial.fields);
  let saveLabel = submitLabel;
  if (pending) saveLabel = 'Saving…';
  return (
    <form className={submissionStyles.draft + ' ' + styles.articleForm + ' ' + styles.pageSetForm} onSubmit={event => {
      event.preventDefault();
      const data = new FormData(event.currentTarget);
      const value = (name: string) => String(data.get(name) ?? '');
      onSubmit({ name: value('name').trim(), fields: sentFields(fields), headlineTemplate: value('headlineTemplate'),
        metaTemplate: value('metaTemplate'), bodyTemplate: value('bodyTemplate') });
    }}>
      <label>Page set name<input name="name" required maxLength={120} defaultValue={initial.name} placeholder="Barbers by city" /></label>
      <FieldsEditor fields={fields} onChange={setFields} />
      <p className="muted">Tags for these fields: <code>{fieldTags(fields.filter(field => field.name))}</code></p>
      <label className={styles.wide}>Headline <span className="optional">Also gives the slug</span>
        <input name="headlineTemplate" required maxLength={300} defaultValue={initial.headlineTemplate}
          placeholder="Online booking for barbers in {{city}}" />
      </label>
      <label className={styles.wide}>Meta description <span className="optional">70 to 160 characters once filled in</span>
        <textarea name="metaTemplate" rows={2} maxLength={500} defaultValue={initial.metaTemplate} />
      </label>
      <label className={styles.wide}>Page in Markdown <span className="optional">
        {'{{#each list}}{{this}}{{/each}} repeats a list, {{#if field}}…{{/if}} keeps a part only when the field has a value'}
      </span>
        <textarea name="bodyTemplate" required rows={12} maxLength={100000} defaultValue={initial.bodyTemplate} />
      </label>
      <div className="actions">
        <button className="primary" disabled={pending}>{saveLabel}</button>
        <button type="button" className="text-button" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

function NewPageSet({ project, onDone }: { project: Project; onDone: (set: PageSet) => void }) {
  const refresh = usePageSetRefresh(project.id);
  const [open, setOpen] = useState(false);
  const create = useMutation({
    mutationFn: (input: PageSetInput) => research<PageSet>(pageSetsPath(project.id), 'POST', input),
    onSuccess: async set => {
      setOpen(false);
      onDone(set);
      await refresh();
    }
  });
  const initial = { name: '', fields: [{ ...blankField(), required: true }], headlineTemplate: '', metaTemplate: '', bodyTemplate: '' };
  return (
    <div className={styles.add}>
      {!open && <button onClick={() => setOpen(true)}>New page set</button>}
      {open && (
        <PageSetForm initial={initial} pending={create.isPending} submitLabel="Create the page set" onSubmit={create.mutate}
          onCancel={() => setOpen(false)} />
      )}
      <ErrorMessage error={create.error} />
    </div>
  );
}

interface AddedRows {
  inserted: number;
  skipped: { line: number; reason: string }[];
  ignored: string[];
}

function AddRows({ project, set }: { project: Project; set: PageSet }) {
  const refresh = usePageSetRefresh(project.id);
  const [text, setText] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const add = useMutation({
    mutationFn: async (): Promise<AddedRows> => {
      const table = rowsFromTable(text, set.fields);
      if ('error' in table) throw new Error(table.error);
      const added: AddedRows = { inserted: 0, skipped: [], ignored: table.ignored };
      const parts = chunks(table.rows, pageRowsPerRequest);
      for (const [part, rows] of parts.entries()) {
        const result = await research<PageRowsResult>(pageSetPath(project.id, set.id) + '/rows', 'POST', { rows });
        added.inserted += result.summary.inserted;
        for (const skipped of result.skipped) {
          const line = table.lines[part * pageRowsPerRequest + skipped.index];
          added.skipped.push({ line, reason: skipped.reason });
        }
      }
      return added;
    },
    onSuccess: async added => {
      if (!added.skipped.length) setText('');
      await refresh();
    }
  });
  const result = add.data;
  let addLabel = 'Add the rows';
  if (add.isPending) addLabel = 'Adding…';
  return (
    <form className={styles.siteForm} onSubmit={event => {
      event.preventDefault();
      setProblem(null);
      add.mutate(undefined, { onError: error => setProblem(error.message) });
    }}>
      <label className={styles.wide}>Rows to add <span className="optional">
        Paste from a spreadsheet or CSV. The first line names the columns; list items are separated by |
      </span>
        <textarea rows={5} required value={text} placeholder={set.fields.map(field => field.name).join(',')}
          onChange={event => setText(event.currentTarget.value)} />
      </label>
      <div className="actions"><button disabled={add.isPending}>{addLabel}</button></div>
      {result && (
        <div role="status">
          <p className="muted">{addedLine(result)}</p>
          {result.skipped.length > 0 && (
            <ul className={submissionStyles.reasons}>
              {result.skipped.map(skipped => <li key={skipped.line}>Line {skipped.line}: {skipped.reason}</li>)}
            </ul>
          )}
          {result.ignored.length > 0 && <p className="muted">{ignoredLine(result.ignored)}</p>}
        </div>
      )}
      {problem && <p role="alert" className={styles.blocking}>{problem}</p>}
    </form>
  );
}

function addedLine(added: AddedRows) {
  const parts: string[] = [];
  let insertedLine = added.inserted + ' rows added.';
  if (added.inserted === 1) insertedLine = '1 row added.';
  parts.push(insertedLine);
  if (added.skipped.length === 1) parts.push('1 row left out:');
  if (added.skipped.length > 1) parts.push(added.skipped.length + ' rows left out:');
  return parts.join(' ');
}

function ignoredLine(columns: string[]) {
  if (columns.length === 1) return 'The ' + columns[0] + ' column names no field, so its values were not added.';
  return 'The ' + columns.join(', ') + ' columns name no field, so their values were not added.';
}

function Preview({ project, set, row }: { project: Project; set: PageSet; row: PageRow }) {
  const preview = useQuery({
    queryKey: ['content-page-preview', project.id, set.id, row.id, set.updatedAt],
    queryFn: ({ signal }) => research<PagePreview>(pageSetPath(project.id, set.id) + '/preview', 'POST', { values: row.values },
      undefined, signal)
  });
  const page = preview.data;
  return (
    <div className={styles.detail + ' ' + styles.pagePreview} aria-label="Page preview">
      <ErrorMessage error={preview.error} />
      {preview.isPending && <p role="status">Rendering the page…</p>}
      {page && (
        <>
          <div>
            <h4>{page.headline}</h4>
            {page.slug && <p className="muted">/{page.slug}</p>}
            <p className="muted">{page.metaDescription}</p>
            {page.refusal && <p className={styles.blocking}>This row is skipped: {page.refusal}</p>}
          </div>
          <Checks checks={page.checks} />
          <pre className={styles.preview}>{page.markdown}</pre>
        </>
      )}
    </div>
  );
}

function RowsTable({ project, set }: { project: Project; set: PageSet }) {
  const refresh = usePageSetRefresh(project.id);
  const [offset, setOffset] = useState(0);
  const [previewed, setPreviewed] = useState<string | null>(null);
  const rows = useQuery({
    queryKey: ['content-page-rows', project.id, set.id, offset],
    queryFn: ({ signal }) => research<PageRow[]>(pageSetPath(project.id, set.id) + '/rows?limit=' + rowsPerScreen + '&offset=' + offset,
      'GET', undefined, undefined, signal)
  });
  const remove = useMutation({
    mutationFn: (rowId: string) => research<PageRow>(pageSetPath(project.id, set.id) + '/rows/' + rowId, 'DELETE'),
    onSuccess: refresh
  });
  const shown = rows.data ?? [];
  const previewRow = shown.find(row => row.id === previewed);
  const hasEarlier = offset > 0;
  const hasLater = offset + rowsPerScreen < set.rows;
  return (
    <div className={styles.detail}>
      <ErrorMessage error={rows.error || remove.error} />
      {rows.isPending && <p role="status">Loading rows…</p>}
      {shown.length > 0 && (
        <div className="table-scroll">
          <table aria-label="Rows">
            <thead>
              <tr>
                {set.fields.map(field => <th key={field.name}>{field.label}</th>)}
                <th>Article</th>
                <th aria-label="Actions" />
              </tr>
            </thead>
            <tbody>
              {shown.map(row => (
                <tr key={row.id}>
                  {rowCells(row, set.fields).map((cell, index) => <td key={set.fields[index].name}>{cell}</td>)}
                  <td>{rowState(row)}</td>
                  <td>
                    <div className={styles.rowActions}>
                      <button className="text-button" aria-expanded={previewed === row.id}
                        onClick={() => setPreviewed(toggled(previewed, row.id))}>Preview</button>
                      <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate(row.id)}>Remove</button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {(hasEarlier || hasLater) && (
        <div className="actions">
          {hasEarlier && <button className="text-button" onClick={() => setOffset(offset - rowsPerScreen)}>Earlier rows</button>}
          {hasLater && <button className="text-button" onClick={() => setOffset(offset + rowsPerScreen)}>Later rows</button>}
        </div>
      )}
      {previewRow && <Preview project={project} set={set} row={previewRow} />}
    </div>
  );
}

function rowState(row: PageRow) {
  if (row.articleId) return 'Draft made';
  return 'Not made yet';
}

function toggled(current: string | null, id: string) {
  if (current === id) return null;
  return id;
}

interface MadePages {
  made: number;
  skipped: { rowId: string; reason: string }[];
  remaining: number;
}

// Each request makes at most 200 pages, so this asks again while the last one made some.
async function makeAll(path: string): Promise<MadePages> {
  const total: MadePages = { made: 0, skipped: [], remaining: 0 };
  const reasons = new Map<string, string>();
  for (let round = 0; round < 10; round++) {
    const result = await research<MakePagesResult>(path, 'POST', {});
    total.made += result.summary.made;
    total.remaining = result.summary.remaining;
    for (const skipped of result.skipped) reasons.set(skipped.rowId, skipped.reason);
    if (result.summary.made === 0) break;
    if (result.summary.remaining === 0) break;
  }
  total.skipped = [...reasons].map(([rowId, reason]) => ({ rowId, reason }));
  return total;
}

function madeLine(made: MadePages) {
  let line = made.made + ' draft articles made.';
  if (made.made === 1) line = '1 draft article made.';
  if (made.made === 0) line = 'No new draft article.';
  if (made.skipped.length === 1) line += ' 1 row was skipped:';
  if (made.skipped.length > 1) line += ' ' + made.skipped.length + ' rows were skipped:';
  return line;
}

function MakePages({ project, set }: { project: Project; set: PageSet }) {
  const refresh = usePageSetRefresh(project.id);
  const make = useMutation({
    mutationFn: () => makeAll(pageSetPath(project.id, set.id) + '/pages'),
    onSuccess: refresh
  });
  const waiting = set.rows - set.made;
  let makeLabel = 'Make the pages';
  if (make.isPending) makeLabel = 'Making…';
  const result = make.data;
  return (
    <div>
      <div className={styles.schedule}>
        <button className="primary" disabled={make.isPending || waiting === 0} onClick={() => make.mutate()}>{makeLabel}</button>
        <span className="muted">{waitingLine(waiting)}</span>
      </div>
      {result && (
        <div role="status">
          <p className="muted">{madeLine(result)}</p>
          {result.skipped.length > 0 && (
            <ul className={submissionStyles.reasons}>
              {result.skipped.map(skipped => <li key={skipped.rowId}>{skipped.reason}</li>)}
            </ul>
          )}
        </div>
      )}
      <ErrorMessage error={make.error} />
    </div>
  );
}

function waitingLine(waiting: number) {
  if (waiting === 0) return 'Every row has its draft. Drafts wait in Articles for your approval.';
  if (waiting === 1) return '1 row has no draft yet. Each draft waits in Articles for your approval.';
  return waiting + ' rows have no draft yet. Each draft waits in Articles for your approval.';
}

function PageSetDetail({ project, set, onRemoved }: { project: Project; set: PageSet; onRemoved: () => void }) {
  const refresh = usePageSetRefresh(project.id);
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const update = useMutation({
    mutationFn: (input: PageSetInput) => research<PageSet>(pageSetPath(project.id, set.id), 'PATCH', input),
    onSuccess: async () => {
      setEditing(false);
      await refresh();
    }
  });
  const remove = useMutation({
    mutationFn: () => research<PageSet>(pageSetPath(project.id, set.id), 'DELETE'),
    onSuccess: async () => {
      onRemoved();
      await refresh();
    }
  });
  let removeLabel = 'Delete it';
  if (remove.isPending) removeLabel = 'Deleting…';
  return (
    <div className={styles.detail}>
      <p className="muted">Tags: <code>{fieldTags(set.fields)}</code></p>
      <div className="actions">
        <button className="text-button" aria-expanded={editing} onClick={() => setEditing(!editing)}>Change templates</button>
        {!removing && <button className="text-button" onClick={() => setRemoving(true)}>Delete</button>}
      </div>
      {removing && (
        <div className="actions">
          <span className="muted">The rows go. The draft articles already made stay in Articles.</span>
          <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate()}>{removeLabel}</button>
          <button className="text-button" onClick={() => setRemoving(false)}>Keep it</button>
        </div>
      )}
      <ErrorMessage error={update.error || remove.error} />
      {editing && (
        <PageSetForm initial={set} pending={update.isPending} submitLabel="Save the page set" onSubmit={update.mutate}
          onCancel={() => setEditing(false)} />
      )}
      <AddRows project={project} set={set} />
      {set.rows > 0 && <RowsTable project={project} set={set} />}
      {set.rows > 0 && <MakePages project={project} set={set} />}
    </div>
  );
}

// One draft article per row of values, for pages that share one shape.
export function PageSets({ project }: { project: Project }) {
  const [open, setOpen] = useState<string | null>(null);
  const sets = useQuery({
    queryKey: ['content-page-sets', project.id],
    queryFn: ({ signal }) => research<PageSet[]>(pageSetsPath(project.id), 'GET', undefined, undefined, signal)
  });
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Page sets</h2>
        {sets.data && <span className="counter">{sets.data.length}</span>}
      </div>
      <NewPageSet project={project} onDone={set => setOpen(set.id)} />
      <ErrorMessage error={sets.error} />
      {sets.isPending && <p role="status">Loading page sets…</p>}
      {sets.data?.length === 0 && (
        <Empty title="No page set yet">
          <p>A page set makes one draft article per row of values, for pages that share one shape, such as one page per city
            or per integration. Each draft waits for your approval.</p>
        </Empty>
      )}
      {sets.data?.map(set => (
        <article className="plan-item" key={set.id}>
          <div className={submissionStyles.row}>
            <div>
              <h3>{set.name}</h3>
              <p className="muted">{pageSetFacts(set)}</p>
            </div>
            <div className="actions">
              <button className="text-button" aria-expanded={open === set.id} onClick={() => setOpen(toggled(open, set.id))}>
                {openLabel(open === set.id)}
              </button>
            </div>
          </div>
          {open === set.id && <PageSetDetail project={project} set={set} onRemoved={() => setOpen(null)} />}
        </article>
      ))}
    </section>
  );
}

function openLabel(isOpen: boolean) {
  if (isOpen) return 'Close';
  return 'Open';
}
