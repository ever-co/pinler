'use client';
import { useEffect } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { request } from '../lib/client';
import { workspaceLabel, type WorkspaceView } from '../lib/workspaces';

export const workspaceChoiceKey = ['workspace-choice'];

export function useWorkspaceChoice() {
  return useQuery({
    queryKey: workspaceChoiceKey,
    queryFn: ({ signal }) => request<WorkspaceView>('/api/workspace', 'GET', undefined, undefined, signal),
    staleTime: 60_000
  });
}

// Shown once a person belongs to more than one workspace, so nothing changes for anyone who was never invited.
export function WorkspaceSwitcher() {
  const choice = useWorkspaceChoice();
  const cleared = choice.data?.cleared === true;
  useEffect(() => {
    if (cleared) window.location.assign('/');
  }, [cleared]);
  const choose = useMutation({
    mutationFn: (tenant: string) => request('/api/workspace', 'POST', { tenant }),
    onSuccess: () => window.location.assign('/')
  });
  const workspaces = choice.data?.workspaces ?? [];
  if (workspaces.length < 2) return null;
  const current = workspaces.find((workspace) => workspace.tenant === choice.data?.current);
  const reader = current?.role === 'viewer';
  let describedBy: string | undefined;
  if (reader) describedBy = 'workspace-reader';
  return (
    <div className="workspace-switch">
      <label htmlFor="workspace">Workspace</label>
      <select
        id="workspace"
        value={choice.data?.current}
        disabled={choose.isPending}
        aria-describedby={describedBy}
        onChange={(event) => choose.mutate(event.target.value)}
      >
        {workspaces.map((workspace, index) => (
          <option key={workspace.tenant} value={workspace.tenant}>
            {workspaceLabel(workspace, index === 0)}
          </option>
        ))}
      </select>
      {reader && (
        <p id="workspace-reader" className="workspace-note">
          You can read this workspace but not change it.
        </p>
      )}
      {choose.isError && (
        <p role="alert" className="workspace-note">
          {choose.error.message}
        </p>
      )}
    </div>
  );
}
