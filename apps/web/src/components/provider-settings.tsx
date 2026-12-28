'use client';
import { useState } from 'react';
import { usePathname, useSearchParams } from 'next/navigation';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { research, request } from '../lib/client';
import { operationName, type Provider } from '../lib/models';
import { ErrorMessage, Status } from './shared';

type Field = { name: string; label: string; secret: boolean; required?: boolean };
type Settings = {
  providerId: string;
  enabled: boolean;
  configured: boolean;
  configuredAt: string | null;
  credentialFields: Field[];
  storedKeys: string[];
  values: Record<string, string>;
  storageAvailable: boolean;
  oauthAvailable: boolean;
};

const states: Record<string, string> = {
  connected: 'Google account connected. Select the property you want to measure.',
  cancelled: 'Google authorization was cancelled.',
  failed: 'Google authorization failed. Start a new connection to try again.',
  expired: 'This authorization has expired. Start a new connection.'
};
export function ConnectionMessage() {
  const query = useSearchParams();
  const state = query.get('connection');
  if (!state || !Object.hasOwn(states, state)) return null;
  return (
    <p role="status" className="notice">
      {states[state]}
    </p>
  );
}

export function ProviderRow({ provider }: { provider: Provider }) {
  return <ConnectionRow connection={provider} detail={provider.capabilities.map(operationName).join(' · ')} />;
}

type Connection = { id: string; name: string; enabled?: boolean; configured: boolean };

// A research provider or a writing model: both keep their keys in the same workspace settings.
export function ConnectionRow({ connection, detail }: { connection: Connection; detail: string }) {
  const [open, setOpen] = useState(false);
  const key = ['provider-settings', connection.id];
  const settings = useQuery({
    queryKey: key,
    enabled: open,
    queryFn: ({ signal }) =>
      research<Settings>('providers/' + connection.id + '/settings', 'GET', undefined, undefined, signal)
  });
  return (
    <article id={'provider-' + connection.id} className="plan-item provider-row">
      <div className="provider-heading">
        <div>
          <h3>{connection.name}</h3>
          <p>{detail}</p>
        </div>
        <Status status={connection.enabled === false ? 'disabled' : connection.configured ? 'ready' : 'setup required'} />
      </div>
      <details onToggle={(e) => setOpen(e.currentTarget.open)}>
        <summary>Manage {connection.name}</summary>
        {open && (
          <>
            <ErrorMessage error={settings.error} />
            {settings.isLoading && <p role="status">Loading settings…</p>}
            {settings.data && (
              <SettingsEditor
                key={JSON.stringify([
                  settings.data.enabled,
                  settings.data.configuredAt,
                  settings.data.storedKeys,
                  settings.data.values
                ])}
                settings={settings.data}
              />
            )}
          </>
        )}
      </details>
    </article>
  );
}

function SettingsEditor({ settings }: { settings: Settings }) {
  const client = useQueryClient();
  const pathname = usePathname();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  const [success, setSuccess] = useState('');
  const [confirmDisconnect, setConfirmDisconnect] = useState(false);
  const [showProperties, setShowProperties] = useState(false);
  const [property, setProperty] = useState('');
  const id = settings.providerId;
  const path = 'providers/' + encodeURIComponent(id);
  const google = id === 'search-console' || id === 'google-analytics';
  const canSelect = google && settings.enabled && (settings.configured || settings.storedKeys.length > 0);
  const properties = useQuery({
    queryKey: ['google-properties', id],
    enabled: showProperties && canSelect,
    queryFn: ({ signal }) =>
      research<{ id: string; label: string }[]>(path + '/properties', 'GET', undefined, undefined, signal),
    retry: false
  });
  async function change(method: 'PATCH' | 'DELETE', body?: unknown) {
    if (busy) return;
    setBusy(true);
    setError(null);
    setSuccess('');
    try {
      const updated = await research<Settings>(path + '/settings', method, body);
      client.setQueryData(['provider-settings', id], updated);
      client.removeQueries({ queryKey: ['google-properties', id] });
      await Promise.all([client.invalidateQueries({ queryKey: ['providers'] }),
        client.invalidateQueries({ queryKey: ['content-writers'] })]);
      setConfirmDisconnect(false);
      setSuccess(method === 'DELETE' ? 'Disconnected.' : 'Settings saved.');
    } catch {
      setError(new Error('Settings could not be saved. Check the values and retry.'));
    } finally {
      setBusy(false);
    }
  }
  async function startConsent() {
    setBusy(true);
    setError(null);
    try {
      const { authorizationUrl } = await request<{ authorizationUrl: string }>('/api/provider-auth/google', 'POST', {
        provider: id,
        returnTo: pathname
      });
      location.assign(authorizationUrl);
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error('Unable to begin Google consent.'));
      setBusy(false);
    }
  }
  function save(form: HTMLFormElement) {
    const data = new FormData(form);
    const credentials: Record<string, string> = {};
    for (const field of settings.credentialFields) {
      const raw = String(data.get(field.name) ?? '');
      const value = field.secret ? raw : raw.trim();
      if (value && (field.secret || value !== settings.values[field.name])) credentials[field.name] = value;
      if (field.secret) {
        const input = form.elements.namedItem(field.name);
        if (input instanceof HTMLInputElement) input.value = '';
      }
    }
    if (!Object.keys(credentials).length) {
      setSuccess('No changed fields.');
      return;
    }
    void change('PATCH', { credentials });
  }
  return (
    <div className="settings-editor">
      <div className="settings-activation">
        <p>{settings.enabled ? 'Enabled for this workspace' : 'Disabled for this workspace'}</p>
        <button disabled={busy} onClick={() => change('PATCH', { enabled: !settings.enabled })}>
          {settings.enabled ? 'Disable provider' : 'Enable provider'}
        </button>
      </div>
      {google && settings.oauthAvailable && (
        <button disabled={busy || !settings.storageAvailable} onClick={startConsent}>
          Connect Google account
        </button>
      )}
      {settings.credentialFields.length > 0 && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            save(e.currentTarget);
          }}
          autoComplete="off"
        >
          {!settings.storageAvailable && (
            <p className="notice">
              An administrator must configure encrypted credential storage before you can save connection details.
            </p>
          )}
          {settings.credentialFields.map((field) => {
            const isProperty = google && (field.name === 'siteUrl' || field.name === 'propertyId');
            const stored = settings.storedKeys.includes(field.name);
            return (
              <label key={field.name}>
                {field.label}
                <span className="optional">
                  {field.secret && stored
                    ? 'Saved · enter a value to replace'
                    : field.required
                      ? 'Required for this provider'
                      : 'Optional'}
                </span>
                <input
                  key={isProperty ? property : undefined}
                  name={field.name}
                  type={field.secret ? 'password' : 'text'}
                  defaultValue={
                    field.secret ? '' : isProperty && property ? property : (settings.values[field.name] ?? '')
                  }
                  autoComplete={field.secret ? 'new-password' : 'off'}
                  disabled={busy || !settings.storageAvailable}
                  spellCheck={false}
                />
              </label>
            );
          })}
          {canSelect && (
            <div className="property-picker">
              <button
                type="button"
                disabled={busy || properties.isFetching}
                onClick={() => (showProperties ? void properties.refetch() : setShowProperties(true))}
              >
                List accessible properties
              </button>
              {properties.isFetching && <p role="status">Loading Google properties…</p>}
              {properties.error && (
                <p role="alert" className="notice error">
                  {properties.error.message}
                </p>
              )}
              {!properties.isError && properties.data?.length === 0 && (
                <p className="muted">This account returned no accessible properties.</p>
              )}
              {!properties.isError && !!properties.data?.length && (
                <label>
                  Accessible property
                  <select value={property} onChange={(e) => setProperty(e.target.value)}>
                    <option value="">Select a property</option>
                    {properties.data.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.label} · {p.id}
                      </option>
                    ))}
                  </select>
                </label>
              )}
            </div>
          )}
          <button className="primary" disabled={busy || !settings.storageAvailable}>
            Save connection settings
          </button>
        </form>
      )}
      {settings.storageAvailable &&
        (settings.storedKeys.length > 0 ||
          (settings.credentialFields.length > 0 && settings.enabled && settings.configured)) && (
          <div>
            {confirmDisconnect ? (
              <div className="disconnect-confirm">
                <p>Remove this workspace’s saved credentials and disable the provider?</p>
                <div className="actions">
                  <button disabled={busy} onClick={() => change('DELETE')}>
                    Confirm disconnect
                  </button>
                  <button disabled={busy} onClick={() => setConfirmDisconnect(false)}>
                    Cancel
                  </button>
                </div>
              </div>
            ) : (
              <button disabled={busy} onClick={() => setConfirmDisconnect(true)}>
                Disconnect provider
              </button>
            )}
          </div>
        )}
      {success && <p role="status">{success}</p>}
      <ErrorMessage error={error} />
    </div>
  );
}
