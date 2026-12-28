'use client';
import { useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentArticle } from '../lib/content';
import type { Project } from '../lib/models';
import {
  toolDescriptionLength, toolHeight, toolHeights, toolLine, toolRuns, toolWritingLine, toolWritingShown, toolWritingTokens,
  toolWritingUnderway, type ArticleTool, type ToolWritingJob,
} from '../lib/article-tools';
import { useWriterChoice, useWriters, WriterPicker } from './content-writing';
import { ErrorMessage, ProjectLink } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

type Saved = (article: ContentArticle) => Promise<void>;
type Opened = 'edit' | 'write' | null;

const formClass = submissionStyles.draft + ' ' + styles.articleForm + ' ' + styles.pageSetForm;

function ToolForm({ article, path, onSaved, onCancel }: {
  article: ContentArticle; path: string; onSaved: Saved; onCancel: () => void;
}) {
  const [problem, setProblem] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: (tool: ArticleTool) => research<ContentArticle>(path + '/tool', 'PUT', { revision: article.revision, ...tool }),
    onSuccess: onSaved
  });
  const current = article.tool;
  let saveLabel = 'Save the tool';
  if (save.isPending) saveLabel = 'Saving…';
  return (
    <form className={formClass} onSubmit={event => {
      event.preventDefault();
      const data = new FormData(event.currentTarget);
      const height = toolHeight(String(data.get('height') ?? ''));
      if (height === null) {
        setProblem('Give a height from ' + toolHeights.min + ' to ' + toolHeights.max + ' pixels.');
        return;
      }
      setProblem(null);
      save.mutate({ title: String(data.get('title') ?? '').trim(), html: String(data.get('html') ?? ''), height });
    }}>
      <div className="form-row">
        <label>Name <span className="optional">Screen readers read it out</span>
          <input name="title" required maxLength={120} defaultValue={current?.title} placeholder="No-show cost calculator" />
        </label>
        <label>Height <span className="optional">Pixels, {toolHeights.min} to {toolHeights.max}</span>
          <input name="height" inputMode="numeric" defaultValue={current?.height ?? toolHeights.fallback} />
        </label>
      </div>
      <label className={styles.wide}>Tool in HTML <span className="optional">
        What goes inside the page body, with its styles and script. It runs with no network and no access to the site.
      </span>
        <textarea name="html" required rows={12} maxLength={100000} defaultValue={current?.html} />
      </label>
      {problem && <p role="alert" className={styles.blocking}>{problem}</p>}
      <ErrorMessage error={save.error} />
      <div className="actions">
        <button className="primary" disabled={save.isPending}>{saveLabel}</button>
        <button type="button" className="text-button" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

// Pinler writes the tool from one line with a model the workspace connected, and it comes back as a version to approve.
function ToolWriter({ project, article, path, onStarted, onCancel }: {
  project: Project; article: ContentArticle; path: string; onStarted: () => Promise<unknown>; onCancel: () => void;
}) {
  const { writers, connected, writer, choose } = useWriterChoice();
  const write = useMutation({
    mutationFn: (input: { writerId: string; description: string }) =>
      research<ToolWritingJob>(path + '/tool/write', 'POST', input),
    onSuccess: onStarted
  });
  if (writers.isPending) return <p role="status">Loading writing models…</p>;
  if (writers.error) return <ErrorMessage error={writers.error} />;
  if (!writer) {
    const base = '/projects/' + encodeURIComponent(project.id);
    return (
      <p className="muted">
        Pinler writes the tool with a model you connect with your own key: <ProjectLink base={base}
          route="providers#writing-models">connect a writing model</ProjectLink>, then come back here.
      </p>
    );
  }
  let askLabel = 'Write it with ' + writer.name;
  if (write.isPending) askLabel = 'Asking…';
  return (
    <form className={formClass} onSubmit={event => {
      event.preventDefault();
      const data = new FormData(event.currentTarget);
      const description = String(data.get('description') ?? '').trim();
      write.mutate({ writerId: writer.id, description });
    }}>
      <label className={styles.wide}>What the tool does <span className="optional">Up to {toolDescriptionLength} characters</span>
        <textarea name="description" required rows={2} maxLength={toolDescriptionLength}
          defaultValue={article.toolWriting?.description} placeholder="A tip calculator for salon bookings" />
      </label>
      <p className="muted">
        {writer.name} writes it from the article on your key, so it spends tokens on that account. The tool comes back
        as a new version to try and approve.
      </p>
      <ErrorMessage error={write.error} />
      <div className="actions">
        <WriterPicker connected={connected} value={writer.id} onChange={choose} />
        <button className="primary" disabled={write.isPending}>{askLabel}</button>
        <button type="button" className="text-button" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

function ToolWritingStatus({ job }: { job: ToolWritingJob }) {
  const writers = useWriters();
  const line = toolWritingLine(job, writers.data ?? []);
  const tokens = toolWritingTokens(job);
  if (toolWritingUnderway(job)) return <p className="muted" role="status">{line}</p>;
  if (job.state === 'failed') {
    return (
      <div>
        <p className={styles.blocking}>{line} {job.error}</p>
        {tokens && <p className="muted">{tokens}</p>}
      </div>
    );
  }
  return <p className="muted">{line} {tokens}</p>;
}

function editLabel(editing: boolean, hasTool: boolean) {
  if (editing) return 'Close';
  if (hasTool) return 'Change the tool';
  return 'Add a mini-tool';
}

function writeLabel(asking: boolean) {
  if (asking) return 'Close';
  return 'Write it for me';
}

// A small calculator or checker the published page runs after the opening paragraph, in a frame cut off from the site.
export function ArticleToolPanel({ project, article, path, onSaved, onWriting }: {
  project: Project; article: ContentArticle; path: string; onSaved: Saved; onWriting: () => Promise<unknown>;
}) {
  const [opened, setOpened] = useState<Opened>(null);
  const editing = opened === 'edit';
  const asking = opened === 'write';
  const toggle = (form: Exclude<Opened, null>) => {
    if (opened === form) {
      setOpened(null);
      return;
    }
    setOpened(form);
  };
  const closeAndSave = async (saved: ContentArticle) => {
    setOpened(null);
    await onSaved(saved);
  };
  const closeAndFollow = async () => {
    setOpened(null);
    await onWriting();
  };
  const remove = useMutation({
    mutationFn: () => research<ContentArticle>(path + '/tool?revision=' + article.revision, 'DELETE'),
    onSuccess: onSaved
  });
  const tool = article.tool;
  const hasPage = tool !== null && article.toolPage !== null;
  const runs = toolRuns(article.checks);
  const showsTool = hasPage && runs;
  const heldBack = hasPage && !runs;
  const job = article.toolWriting;
  const writing = toolWritingUnderway(job);
  const jobShown = job !== null && toolWritingShown(job, article);
  let removeLabel = 'Remove the tool';
  if (remove.isPending) removeLabel = 'Removing…';
  return (
    <div>
      <h3>Mini-tool</h3>
      {tool && <p className="muted">{toolLine(tool)}</p>}
      {!tool && !opened && !writing && (
        <p className="muted">No mini-tool. Add a small calculator or checker that runs on the page after the opening paragraph.</p>
      )}
      {jobShown && <ToolWritingStatus job={job} />}
      {showsTool && (
        <iframe className={styles.toolFrame} sandbox="allow-scripts" srcDoc={article.toolPage ?? undefined}
          title={tool.title} height={tool.height} />
      )}
      {heldBack && <p className="muted">The tool runs here once its checks marked to fix are fixed.</p>}
      <ErrorMessage error={remove.error} />
      <div className="actions">
        <button className="text-button" aria-expanded={editing} onClick={() => toggle('edit')}>
          {editLabel(editing, tool !== null)}
        </button>
        {!writing && (
          <button className="text-button" aria-expanded={asking} onClick={() => toggle('write')}>{writeLabel(asking)}</button>
        )}
        {tool && (
          <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate()}>{removeLabel}</button>
        )}
      </div>
      {editing && <ToolForm article={article} path={path} onSaved={closeAndSave} onCancel={() => setOpened(null)} />}
      {asking && !writing && (
        <ToolWriter project={project} article={article} path={path} onStarted={closeAndFollow}
          onCancel={() => setOpened(null)} />
      )}
    </div>
  );
}
