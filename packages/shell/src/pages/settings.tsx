// SPDX-License-Identifier: Apache-2.0
import { allows, type Composition, labelOf, missingRole, type Placed, type SettingsSection } from '@ever-pinler/contract-feature';
import { Part, screenOf, useFrame } from '@ever-pinler/contract-feature/view';
import { Empty, SectionPages } from '@ever-pinler/kit-ui';
import { createMemo, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { type Refusal, Refused } from './refused.tsx';

// After a change of modules the same sections come in new wrappers. What is open stays open, with the focus in it.
const isSameSection = (one?: Placed<SettingsSection>, other?: Placed<SettingsSection>) => one?.entry === other?.entry;

/** The settings of the workspace, one section at a time. Without a part in the address the first one is open. */
export function SettingsPage(props: { part?: string }) {
  const frame = useFrame();
  const session = useSession();
  const sectionsOf = (features: Composition) =>
    features.settingsSections.filter(({ entry }) => allows(entry.when, frame.viewer()));
  const sections = createMemo(() => sectionsOf(frame.features()));
  const open = createMemo(
    () => {
      if (props.part === undefined) return sections()[0];
      return sections().find(({ entry }) => entry.id === props.part);
    },
    { equals: isSameSection },
  );
  const pages = () => sections().map(({ feature, entry }) => ({ href: `/settings/${entry.id}`, label: labelOf(feature, entry.label) }));
  const openPage = () => {
    const shown = open();
    return shown && `/settings/${shown.entry.id}`;
  };
  /** Why the section in the address is not among them. Nothing for one this build does not know. */
  const refusal = (): Refusal | undefined => {
    const isAsked = ({ entry }: Placed<SettingsSection>) => entry.id === props.part;
    const asked = session.built.settingsSections.find(isAsked);
    if (!asked) return undefined;
    const role = missingRole(asked.entry.when, frame.viewer());
    if (role) return { state: 'not_your_role', role };
    if (!allows(asked.entry.when, frame.viewer())) return undefined;
    if (session.isSwitchedOff((features) => features.settingsSections.some(isAsked))) return { state: 'off_workspace' };
    return { state: 'not_installed', name: labelOf(asked.feature, asked.entry.label) };
  };
  return (
    <div class="section-content">
      <Show when={sections().length > 1}>
        <SectionPages label={text('settings')} pages={pages()} open={openPage()} />
      </Show>
      <Show
        when={open()}
        keyed
        fallback={
          <Show when={refusal()} fallback={<Empty title={text('missingTitle')} />}>
            {(shown) => <Refused refusal={shown()} viewer={frame.viewer()} />}
          </Show>
        }
      >
        {({ feature, entry }) => {
          const Section = screenOf(feature, entry.view);
          return (
            <Part>
              <Section />
            </Part>
          );
        }}
      </Show>
    </div>
  );
}
