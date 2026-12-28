'use client';
import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { PanelLeft, PanelRight, Maximize2, X } from 'lucide-react';
import { request, research } from '../lib/client';
import { researchQuestions, type ResearchIntent, type ChatReply, type ResearchCommand } from '../lib/chat-types';
import { ErrorMessage } from './shared';
import { NewResearchCommand } from './new-research-command';
import { takeRequestFor } from '../lib/visitor';

export type ChatMode = 'left' | 'right' | 'full' | 'closed';
type Turn = { id: string; question: string; response: ChatReply; model: boolean };

// The request typed on the website opens the conversation. Ever SI answers with what can be measured right away.
function firstTurn(request: string, visitor: boolean): Turn {
  const lines = [
    'Here is where to start. A site audit and a saved AI answer run now at no cost. A check that uses a search or answer provider shows its estimate before anything runs.'
  ];
  if (visitor) lines.push('Provider checks and schedules need an account. Everything you do here moves into it when you sign up.');
  return {
    id: crypto.randomUUID(),
    question: request,
    response: { text: lines.join('\n\n'), links: [], form: 'new-research' },
    model: false
  };
}

export function AssistantPanel({
  projectId,
  mode,
  onMode,
  onFollow,
  visitor = false
}: {
  projectId: string;
  mode: ChatMode;
  onMode: (mode: ChatMode) => void;
  onFollow: () => void;
  visitor?: boolean;
}) {
  const [turns, setTurns] = useState<Turn[]>([]);
  const handedOver = useRef(false);
  useEffect(() => {
    if (handedOver.current) return;
    handedOver.current = true;
    const request = takeRequestFor(projectId);
    if (request) setTurns([firstTurn(request, visitor)]);
  }, [projectId, visitor]);
  const [question, setQuestion] = useState('');
  const [allowModel, setAllowModel] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const opened = mode !== 'closed';
  useEffect(() => {
    if (opened) heading.current?.focus();
  }, [opened]);
  const api = '/api/assistant/' + encodeURIComponent(projectId);
  const state = useQuery({
    queryKey: ['assistant-status', projectId],
    enabled: mode !== 'closed',
    queryFn: ({ signal }) => request<{ modelConfigured: boolean; workspaceRef?: string }>(api, 'GET', undefined, undefined, signal)
  });
  const ask = useMutation({
    mutationFn: async (input: { label: string; action: ResearchIntent | 'ask' }) => {
      const usingModel = input.action === 'ask';
      const body = usingModel
        ? {
            action: 'ask',
            question: input.label,
            allowModel,
            previous: turns
              .filter((t) => t.model)
              .slice(-3)
              .map((t) => t.question)
          }
        : { action: input.action, term: input.action === 'find' ? input.label : '' };
      const response = await request<ChatReply>(api, 'POST', body);
      return { id: crypto.randomUUID(), question: input.label, response, model: usingModel };
    },
    onSuccess: (turn) => {
      setTurns((history) => [...history.slice(-29), turn]);
      setQuestion('');
    }
  });
  if (!opened && !turns.length) return null;
  const withModel = state.data?.modelConfigured === true && allowModel;
  return (
    <aside id="ever-si-panel" className="assistant-panel" aria-label="Ever SI" hidden={!opened}>
      <div className="assistant-top">
        <h2 ref={heading} tabIndex={-1}>
          Ever SI
        </h2>
        <div className="placement" role="group" aria-label="Panel placement">
          {(
            [
              { mode: 'left', label: 'Place on left', icon: PanelLeft },
              { mode: 'right', label: 'Place on right', icon: PanelRight },
              { mode: 'full', label: 'Expand panel', icon: Maximize2 }
            ] as const
          ).map((item) => (
            <button
              key={item.mode}
              aria-label={item.label}
              title={item.label}
              aria-pressed={mode === item.mode}
              onClick={() => onMode(item.mode)}
            >
              <item.icon aria-hidden="true" />
            </button>
          ))}
          <button aria-label="Close Ever SI" title="Close Ever SI" onClick={() => onMode('closed')}>
            <X aria-hidden="true" />
          </button>
        </div>
      </div>
      <p className="muted">Temporary project chat. Reloading clears this conversation.</p>
      <div className="assistant-turns" role="log" aria-label="Conversation" aria-live="polite">
        {turns.map((turn) => (
          <section className="turn" key={turn.id}>
            <p className="turn-question">{turn.question}</p>
            <h3>Ever SI</h3>
            <p className="turn-answer">{turn.response.text}</p>
            {turn.response.form === 'new-research' && (
              <NewResearchCommand projectId={projectId} requestKey={turn.id} onFollow={onFollow} />
            )}
            <ul>
              {turn.response.links.map((link, i) => (
                <li key={link.path + '-' + i}>
                  <Link href={link.path} onClick={onFollow}>
                    {link.label}
                  </Link>
                </li>
              ))}
            </ul>
            {turn.response.commands?.map((command) => (
              <CommandButton
                key={command.kind + command.id}
                command={command}
                projectId={projectId}
                onFollow={onFollow}
              />
            ))}
          </section>
        ))}
      </div>
      <div className="assistant-tools">
        <h3>Project research</h3>
        <div className="assistant-prompts">
          {Object.entries(researchQuestions).map(([action, label]) => (
            <button
              key={action}
              disabled={ask.isPending}
              onClick={() => ask.mutate({ action: action as ResearchIntent, label })}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (question.trim()) ask.mutate({ action: withModel ? 'ask' : 'find', label: question.trim() });
        }}
      >
        {state.data?.modelConfigured && (
          <label className="check">
            <input
              type="checkbox"
              checked={allowModel}
              onChange={(e) => {
                setAllowModel(e.target.checked);
                setQuestion('');
              }}
            />
            Send my questions to the workspace model
          </label>
        )}
        <label>
          {withModel ? 'Research question' : 'Find text in recent evidence'}
          <textarea
            rows={2}
            value={question}
            required
            maxLength={withModel ? 800 : 160}
            onChange={(e) => setQuestion(e.target.value)}
          />
        </label>
        <button className="primary" type="submit" disabled={!question.trim() || ask.isPending}>
          {ask.isPending ? 'Reading research…' : withModel ? 'Ask Ever SI' : 'Find evidence'}
        </button>
      </form>
      <ErrorMessage error={ask.error || state.error} />
      {state.data && !visitor && (
        <p className="assistant-availability">
          {state.data.modelConfigured ? 'Workspace model configured.' : 'No workspace model configured.'} Company
          context is unavailable in this installation.
        </p>
      )}
      {state.data?.workspaceRef && !state.data.modelConfigured && !visitor && (
        <details className="assistant-model-setup">
          <summary>Set up a workspace model</summary>
          <p>Give your operator this workspace reference to enable natural-language research questions.</p>
          <code>{state.data.workspaceRef}</code>
        </details>
      )}
      {turns.length > 0 && (
        <button
          className="quiet"
          disabled={ask.isPending}
          onClick={() => {
            setTurns([]);
            ask.reset();
          }}
        >
          Clear conversation
        </button>
      )}
    </aside>
  );
}

function CommandButton({
  command,
  projectId,
  onFollow
}: {
  command: ResearchCommand;
  projectId: string;
  onFollow: () => void;
}) {
  const cache = useQueryClient();
  const [confirm, setConfirm] = useState(false);
  const [requestId] = useState(() => crypto.randomUUID());
  const base = 'projects/' + encodeURIComponent(projectId);
  const execute = useMutation({
    mutationFn: async () => {
      if (command.kind === 'prepare-brief') {
        const brief = await research<{ id: string }>(base + '/briefs', 'POST', { runId: command.id });
        return { path: '/' + base + '/briefs#brief-' + encodeURIComponent(brief.id), label: 'Open prepared brief' };
      }
      const run = await research<{ id: string }>(
        base + '/watchlist/' + encodeURIComponent(command.id) + '/runs',
        'POST',
        {},
        requestId
      );
      return { path: '/' + base + '/runs/' + encodeURIComponent(run.id), label: 'Open research run' };
    },
    onSuccess: () => {
      const lists = command.kind === 'prepare-brief' ? ['briefs'] : ['runs', 'dashboard', 'actions'];
      for (const list of lists) void cache.invalidateQueries({ queryKey: [list, projectId] });
    }
  });
  if (execute.data)
    return (
      <Link href={execute.data.path} onClick={onFollow}>
        {execute.data.label}
      </Link>
    );
  return (
    <div className="chat-command">
      {confirm ? (
        <>
          <p>Running this check may consume provider credits.</p>
          <button disabled={execute.isPending} onClick={() => execute.mutate()}>
            Confirm run
          </button>
          <button disabled={execute.isPending} onClick={() => setConfirm(false)}>
            Cancel
          </button>
        </>
      ) : (
        <button
          disabled={execute.isPending}
          onClick={() => (command.kind === 'run-watch' ? setConfirm(true) : execute.mutate())}
        >
          {command.label}
        </button>
      )}
      <ErrorMessage error={execute.error} />
    </div>
  );
}
