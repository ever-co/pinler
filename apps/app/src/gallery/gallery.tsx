// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/assistant.css';
import '@ever-pinler/kit-ui/entry.css';
import '@ever-pinler/kit-ui/research.css';
import { ChoiceList, Dialog, Field, Menu, SettingsList, SettingsRow, Switch, Tabs } from '@ever-pinler/kit-ui';
import { createSignal } from 'solid-js';
import { KitGroups } from './groups.tsx';

/** The dialog, menu, choice list, fields and tabs of the kit, and the links to its other pages. */
export default function Gallery() {
  const [open, setOpen] = createSignal(false);
  const [picked, setPicked] = createSignal('');
  const [market, setMarket] = createSignal<string | null>(null);
  const [watched, setWatched] = createSignal(false);
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <h1>Kit</h1>
      </header>
      <div class="section-content">
        <KitGroups current="/kit" />
        <section class="panel" aria-labelledby="dialog-heading">
          <h2 id="dialog-heading">Dialog</h2>
          <div class="actions">
            <button type="button" class="primary" onClick={() => setOpen(true)}>
              Rename project
            </button>
          </div>
          <Dialog
            open={open()}
            onOpenChange={setOpen}
            title="Rename project"
            description="The address of the site stays as it is."
            closeLabel="Close"
          >
            <form
              onSubmit={(event) => {
                event.preventDefault();
                setOpen(false);
              }}
            >
              <label>
                Project name
                <input name="name" required />
              </label>
              <button type="submit" class="primary">
                Save name
              </button>
            </form>
          </Dialog>
        </section>
        <section class="panel" aria-labelledby="menu-heading">
          <h2 id="menu-heading">Menu</h2>
          <div class="actions">
            <Menu
              label="Export"
              entries={[
                { id: 'table', label: 'As a table', icon: 'arrow-down-to-line', onSelect: () => setPicked('table') },
                { id: 'copy', label: 'Copy the text', icon: 'copy', onSelect: () => setPicked('copy') },
                { id: 'mail', label: 'By email', disabled: true, onSelect: () => setPicked('mail') },
              ]}
            />
            <p role="status">{picked() && `Chosen: ${picked()}`}</p>
          </div>
        </section>
        <section class="panel" aria-labelledby="select-heading">
          <h2 id="select-heading">Select</h2>
          <ChoiceList
            label="Market"
            placeholder="Choose a market"
            value={market()}
            onChange={setMarket}
            choices={[
              { value: 'US', label: 'United States' },
              { value: 'GB', label: 'United Kingdom' },
              { value: 'BG', label: 'Bulgaria' },
            ]}
          />
        </section>
        <section class="panel" aria-labelledby="fields-heading">
          <h2 id="fields-heading">Fields</h2>
          <form onSubmit={(event) => event.preventDefault()}>
            <Field label="Checks a day" help="Each check costs one request." problem="It must be 24 or less.">
              {(control) => (
                <input
                  id={control.id}
                  type="number"
                  defaultValue="30"
                  aria-describedby={control.describedBy}
                  aria-invalid={control.invalid}
                />
              )}
            </Field>
            <Field label="Watch this page" note="Optional">
              {(control) => (
                <Switch id={control.id} describedBy={control.describedBy} on={watched()} onSwitch={setWatched} />
              )}
            </Field>
            <Field label="Keep the history">
              {(control) => <Switch id={control.id} on disabled onSwitch={setWatched} />}
            </Field>
          </form>
        </section>
        <section class="panel" aria-labelledby="settings-heading">
          <h2 id="settings-heading">Settings list</h2>
          <SettingsList label="Sign-in methods">
            <SettingsRow
              icon="key-round"
              name="Passkey"
              line="Added on 2 December 2026"
              action={
                <button type="button" class="quiet">
                  Remove
                </button>
              }
            />
            <SettingsRow
              icon="send"
              name="Email link"
              line="Sent to owner@example.com"
              action={
                <button type="button" class="quiet">
                  Change
                </button>
              }
            />
          </SettingsList>
        </section>
        <section class="panel" aria-labelledby="tabs-heading">
          <h2 id="tabs-heading">Tabs</h2>
          <Tabs
            label="Reports"
            tabs={[
              { id: 'week', label: 'This week', content: () => <p>Seven checks ran this week.</p> },
              { id: 'month', label: 'This month', content: () => <p>Thirty checks ran this month.</p> },
            ]}
          />
        </section>
      </div>
    </main>
  );
}
