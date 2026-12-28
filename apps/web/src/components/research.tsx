'use client';
import { Fragment, useState, type ReactNode } from 'react';
import { useRouter } from 'next/navigation';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import {
  indexedPlatformNames,
  operationName,
  type Field,
  type Project,
  type Provider,
  type Run,
  type Schedule
} from '../lib/models';
import { Empty, ErrorMessage } from './shared';

export function useProviders() {
  return useQuery({
    queryKey: ['providers'],
    queryFn: ({ signal }) => research<Provider[]>('providers', 'GET', undefined, undefined, signal)
  });
}

export function Research({ project, base }: { project: Project; base: string }) {
  return (
    <section className="panel form-panel">
      <h2>Research setup</h2>
      <ProviderPicker>
        {(provider, capability) => (
          <ResearchInput project={project} base={base} provider={provider} capability={capability} />
        )}
      </ProviderPicker>
    </section>
  );
}

export function ProviderPicker({
  children
}: {
  children: (provider: Provider, capability: string) => ReactNode;
}) {
  const providers = useProviders();
  const [providerId, setProviderId] = useState('');
  const [capability, setCapability] = useState('');
  const selected =
    providers.data?.find((p) => p.id === providerId && p.configured) ??
    providers.data?.find((p) => p.configured);
  const operation = selected?.capabilities.includes(capability) ? capability : selected?.capabilities[0];
  if (providers.isPending) return <p role="status">Loading providers…</p>;
  if (providers.error) return <ErrorMessage error={providers.error} />;
  if (!selected || !operation)
    return (
      <Empty title="No research providers available">
        <p>Ask your administrator to enable a provider for this workspace.</p>
      </Empty>
    );
  return (
    <div className="stack">
      <div className="form-row">
        <label>
          Provider
          <select
            value={selected.id}
            onChange={(e) => {
              setProviderId(e.target.value);
              setCapability('');
            }}
          >
            {providers.data?.map((p) => (
              <option value={p.id} key={p.id} disabled={!p.configured}>
                {p.name}
                {!p.configured ? ' · setup required' : ''}
              </option>
            ))}
          </select>
        </label>
        <label>
          Operation
          <select value={operation} onChange={(e) => setCapability(e.target.value)}>
            {selected.capabilities.map((c) => (
              <option value={c} key={c}>
                {operationName(c)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <Fragment key={selected.id + '/' + operation}>{children(selected, operation)}</Fragment>
    </div>
  );
}
export function ProviderFields({
  provider,
  capability,
  onValue
}: {
  provider: Provider;
  capability: string;
  onValue?: (name: string, value: string) => void;
}) {
  const operation = provider.operations?.[capability];
  return (
    <>
      {operation?.description && <p className="muted">{operation.description}</p>}
      {operation ? (
        operation.fields.map((f) => <InputField key={f.name} field={f} capability={capability} onValue={onValue} />)
      ) : (
        <label>
          Provider input (JSON)
          <textarea name="raw" defaultValue="{}" required rows={6} />
        </label>
      )}
    </>
  );
}

function InputField({ field, capability, onValue }: { field: Field; capability: string; onValue?: (name: string, value: string) => void }) {
  const platform = field.name === 'platform' && (capability === 'market-sources' || capability === 'market-history');
  const date = capability === 'market-history' && (field.name === 'dateFrom' || field.name === 'dateTo');
  const props = {
    name: field.name,
    required: !!field.required,
    placeholder: field.placeholder,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>) =>
      onValue?.(field.name, e.target.value)
  };
  return (
    <label>
      {field.label}
      {!field.required && <span className="optional">Optional</span>}
      {field.type === 'textarea' ? (
        <textarea rows={6} {...props} />
      ) : field.type === 'select' ? (
        <select {...props} defaultValue="">
          <option value="">{field.required ? 'Choose an option' : platform ? 'Google AI Overviews (default)' : 'Default'}</option>
          {field.options?.map((o) => (
            <option key={o} value={o}>{platform ? indexedPlatformNames[o] ?? o : o}</option>
          ))}
        </select>
      ) : (
        <input type={date ? 'date' : field.type === 'number' ? 'number' : 'text'} step={field.step} min={field.min} max={field.max} {...props} />
      )}
    </label>
  );
}
export function researchPayload(provider: Provider, capability: string, form: FormData) {
  const operation = provider.operations?.[capability];
  let input: Record<string, unknown> = {};
  if (operation) {
    for (const field of operation.fields) {
      const value = String(form.get(field.name) ?? '').trim();
      if (value) input[field.name] = field.type === 'number' ? Number(value) : value;
    }
  } else {
    const parsed: unknown = JSON.parse(String(form.get('raw') || '{}'));
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed))
      throw new Error('Enter a JSON object for this provider.');
    input = parsed as Record<string, unknown>;
  }

  return { providerId: provider.id, capability, input };
}

export type RunEstimate = {
  meteredRuns: number;
  plannedCalls: number | null;
  cost: { currency: string; minimum: number; maximum: number; samples: number } | null;
};

export function EstimateNotice({ estimate }: { estimate: RunEstimate }) {
  return (
    <p className="notice" role="status">
      {estimate.plannedCalls != null
        ? `One run reserves ${estimate.plannedCalls} supplier call${estimate.plannedCalls === 1 ? '' : 's'}.`
        : `${estimate.meteredRuns} metered run${estimate.meteredRuns === 1 ? '' : 's'} per check.`}{' '}
      {estimate.cost
        ? `Previously reported cost: ${estimate.cost.minimum}–${estimate.cost.maximum} ${estimate.cost.currency}, from ${estimate.cost.samples} comparable runs.`
        : 'No comparable cost data is available.'}
    </p>
  );
}

function ResearchInput({
  project,
  base,
  provider,
  capability
}: {
  project: Project;
  base: string;
  provider: Provider;
  capability: string;
}) {
  const router = useRouter();
  const client = useQueryClient();
  const [repeat, setRepeat] = useState(false);
  const [saveItem, setSaveItem] = useState(false);
  const operation = provider.operations?.[capability];
  const [values, setValues] = useState<Record<string, string>>({});
  const snapshot = operation?.sampleFields?.some((field) => !!values[field]?.trim()) ?? false;
  const recurring = repeat && !snapshot;
  function changeValue(name: string, value: string) {
    estimate.reset();
    setValues((previous) => ({ ...previous, [name]: value }));
  }
  const estimate = useMutation({
    mutationFn: (form: FormData) =>
      research<RunEstimate>(
        'projects/' + project.id + '/estimates',
        'POST',
        researchPayload(provider, capability, form)
      )
  });
  const submit = useMutation({
    mutationFn: async (form: FormData) => {
      const payload = researchPayload(provider, capability, form);
      if (saveItem) {
        await research('projects/' + project.id + '/watchlist', 'POST', {
          ...payload,
          kind: String(form.get('kind')),
          name: String(form.get('name'))
        });
        return { route: 'watchlist' };
      }
      if (recurring) {
        const schedule = await research<Schedule>('projects/' + project.id + '/schedules', 'POST', {
          ...payload,
          intervalMinutes: Number(form.get('interval'))
        });
        return { route: 'schedules', schedule };
      }
      const run = await research<Run>(
        'projects/' + project.id + '/runs',
        'POST',
        payload,
        crypto.randomUUID()
      );
      return { route: 'runs', run };
    },
    onSuccess: (result) => {
      if (result.run) client.setQueryData(['run', project.id, result.run.id], result.run);
      void client.invalidateQueries({ queryKey: [result.route, project.id] });
      router.push(base + '/' + result.route + (result.run ? '/' + result.run.id : ''));
    }
  });
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        submit.mutate(new FormData(e.currentTarget));
      }}
    >
      <ProviderFields provider={provider} capability={capability} onValue={changeValue} />
      <fieldset className="schedule-controls">
        <legend>Save or repeat</legend>
        <label className="check">
          <input type="checkbox" checked={saveItem} onChange={(e) => setSaveItem(e.target.checked)} />
          Save to watchlist
        </label>
        {saveItem && (
          <div className="form-row">
            <label>
              Watchlist name
              <input name="name" required maxLength={120} />
            </label>
            <label>
              Item type
              <select
                name="kind"
                defaultValue={
                  (
                    {
                      audit: 'page',
                      keywords: 'keyword',
                      rank: 'keyword',
                      'local-grid': 'keyword',
                      answers: 'prompt',
                      'market-sources': 'keyword',
                      'market-history': 'domain',
                      backlinks: 'domain',
                      domain: 'domain'
                    } as Record<string, string>
                  )[capability] ?? 'custom'
                }
              >
                <option value="keyword">Keyword</option>
                <option value="prompt">Buyer question</option>
                <option value="page">Page</option>
                <option value="domain">Domain</option>
                <option value="custom">Custom</option>
              </select>
            </label>
          </div>
        )}
        {!saveItem && (
          <>
            <label className="check">
              <input
                type="checkbox"
                disabled={snapshot}
                checked={recurring}
                onChange={(e) => setRepeat(e.target.checked)}
              />
              Schedule recurring research
            </label>
            {snapshot && (
              <p className="muted">
                Imported evidence is a single observation. Use live collection for recurring checks.
              </p>
            )}
            {recurring && (
              <label>
                Check every
                <select name="interval" defaultValue="1440">
                  <option value="60">Hour</option>
                  <option value="1440">Day</option>
                  <option value="10080">Week</option>
                  <option value="43200">30 days</option>
                </select>
              </label>
            )}
          </>
        )}
      </fieldset>
      <button
        type="button"
        disabled={estimate.isPending}
        onClick={(e) => {
          const form = e.currentTarget.form;
          if (form?.reportValidity()) estimate.mutate(new FormData(form));
        }}
      >
        Estimate one run
      </button>
      {estimate.data && <EstimateNotice estimate={estimate.data} />}
      <ErrorMessage error={submit.error || estimate.error} />
      <button disabled={submit.isPending} className="primary">
        {submit.isPending
          ? 'Submitting…'
          : saveItem
            ? 'Save watchlist item'
            : recurring
              ? 'Create schedule'
              : 'Run research'}
      </button>
    </form>
  );
}
