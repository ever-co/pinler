'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { writingLine, type QueuedHeadline, type Writer, type WritingJob } from '../lib/content';
import { ConnectionRow } from './provider-settings';
import { ErrorMessage, ProjectLink } from './shared';
import styles from './content.module.css';

export function useWriters() {
  return useQuery({
    queryKey: ['content-writers'],
    queryFn: ({ signal }) => research<Writer[]>('writers', 'GET', undefined, undefined, signal)
  });
}

// The connected models and the one chosen: the first until the person picks another.
export function useWriterChoice() {
  const writers = useWriters();
  const [choice, setChoice] = useState('');
  const connected = writers.data?.filter(writer => writer.configured) ?? [];
  const writer = connected.find(entry => entry.id === choice) ?? connected[0] ?? null;
  return { writers, connected, writer, choose: setChoice };
}

// With one connected model there is nothing to choose.
export function WriterPicker({ connected, value, onChange }: {
  connected: Writer[]; value: string; onChange: (writerId: string) => void;
}) {
  if (connected.length < 2) return null;
  return (
    <select aria-label="Writing model" value={value} onChange={event => onChange(event.currentTarget.value)}>
      {connected.map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}
    </select>
  );
}

export function WriteWithPinler({ project, item, base, onStarted }: {
  project: Project; item: QueuedHeadline; base: string; onStarted: () => void;
}) {
  const client = useQueryClient();
  const { writers, connected, writer, choose } = useWriterChoice();
  const write = useMutation({
    mutationFn: (writerId: string) => research<WritingJob>(
      'projects/' + project.id + '/content/headlines/' + item.id + '/write', 'POST', { writerId }),
    onSuccess: async () => {
      onStarted();
      await client.invalidateQueries({ queryKey: ['content-queue', project.id] });
    }
  });
  if (writers.isPending) return null;
  if (!writer) {
    return (
      <p className="muted">
        Pinler can also write it for you: <ProjectLink base={base} route="providers#writing-models">connect a writing
        model</ProjectLink> with your own key.
      </p>
    );
  }
  return (
    <div className={styles.detail}>
      <ErrorMessage error={writers.error || write.error} />
      <p className="muted">Pinler can write it with {writer.name} on your key. The draft lands under Articles with its checks.</p>
      <div className="actions">
        <WriterPicker connected={connected} value={writer.id} onChange={choose} />
        <button className="primary" disabled={write.isPending} onClick={() => write.mutate(writer.id)}>
          {write.isPending ? 'Asking…' : 'Write it with ' + writer.name}
        </button>
      </div>
    </div>
  );
}

// The queued headline's own line: progress while it is written, the reason when the last attempt failed.
export function WritingStatus({ item }: { item: QueuedHeadline }) {
  const writers = useWriters();
  const job = item.writing;
  if (!job || job.state === 'done') return null;
  const line = writingLine(job, writers.data ?? []);
  if (job.state === 'failed') return <p className={styles.blocking}>{line} {job.error}</p>;
  return <p className="muted" role="status">{line}</p>;
}

export function WritingModels() {
  const writers = useWriters();
  return (
    <section className="panel" id="writing-models">
      <div className="panel-title">
        <h2>Writing models</h2>
      </div>
      <p className="muted">
        Pinler writes the articles of your content plan with a model you connect with your own key. Each article spends
        tokens on that account, and every draft waits for your approval.
      </p>
      <ErrorMessage error={writers.error} />
      {writers.isPending && <p role="status">Loading writing models…</p>}
      <div className="provider-list">
        {writers.data?.map(writer => (
          <ConnectionRow key={writer.id} connection={writer} detail="Writes articles for the content plan" />
        ))}
      </div>
    </section>
  );
}
