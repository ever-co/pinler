'use client';
import { useEffect, useState } from 'react';
import { useRouter } from 'next/navigation';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { ErrorMessage } from './shared';
import { keepRequest, pendingRequest, siteInRequest } from '../lib/visitor';

export function NewProject() {
  const router = useRouter();
  const client = useQueryClient();
  const [request, setRequest] = useState<string | null>(null);
  const [site, setSite] = useState('');
  useEffect(() => {
    const pending = pendingRequest();
    if (!pending || pending.projectId) return;
    setRequest(pending.text);
    setSite(siteInRequest(pending.text) ?? '');
  }, []);
  const create = useMutation({
    mutationFn: (form: FormData) => research<Project>('projects', 'POST', Object.fromEntries(form.entries())),
    onSuccess: (project) => {
      client.setQueryData<Project[]>(['projects'], (previous) => [
        project,
        ...(previous ?? []).filter((p) => p.id !== project.id)
      ]);
      void client.invalidateQueries({ queryKey: ['projects'] });
      const base = '/projects/' + encodeURIComponent(project.id);
      if (!request) {
        router.push(base + '/overview');
        return;
      }
      keepRequest({ text: request, projectId: project.id });
      router.push(base + '/si');
    }
  });
  return (
    <section className="panel form-panel">
      <h2>Project details</h2>
      {request && (
        <div className="notice">
          <p>Your request: {request}</p>
          {site ? (
            <p>Check the details, then create the project. Ever SI opens with your request once it exists.</p>
          ) : (
            <p>Which site should Pinler study for it? Ever SI opens with your request once the project exists.</p>
          )}
        </div>
      )}
      <form
        key={site}
        onSubmit={(e) => {
          e.preventDefault();
          create.mutate(new FormData(e.currentTarget));
        }}
      >
        <label>
          Project name
          <input name="name" required autoComplete="off" maxLength={120} defaultValue={site} />
        </label>
        <label>
          Site domain
          <input
            name="domain"
            required
            placeholder="example.com"
            autoCapitalize="none"
            autoCorrect="off"
            defaultValue={site}
          />
        </label>
        <div className="form-row">
          <label>
            Market
            <input name="market" defaultValue="US" required />
          </label>
          <label>
            Language
            <input name="language" defaultValue="en" required />
          </label>
        </div>
        <ErrorMessage error={create.error} />
        <button className="primary" disabled={create.isPending}>
          {create.isPending ? 'Creating…' : 'Create project'}
        </button>
      </form>
    </section>
  );
}
