// SPDX-License-Identifier: Apache-2.0
// The section "Mentions" of a project: its panels stand in the order of the work, from the questions to the pitches.
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { getBuyerQuestions, listProviders } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { CitedPages } from './cited-pages.tsx';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { Pitches } from './pitches-panel.tsx';
import { Prospects } from './prospects-panel.tsx';
import { Questions } from './questions-panel.tsx';
import { Tracking } from './tracking-panel.tsx';

export default function Mentions(props: SectionProps) {
  const project = () => props.project.id;
  const questions = query(() => ({
    key: keys.questions(project()),
    read: (signal) => getBuyerQuestions({ path: { id: project() }, signal }),
  }));
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const [editing, setEditing] = createSignal(false);
  const saved = () => questions.data()?.questions.length ?? 0;
  const neverSaved = () => questions.data()?.revision === 0;
  const mayChange = createMayChange();
  // The form is there from the start while nothing was ever saved.
  const open = () => mayChange() && (editing() || neverSaved());
  return (
    <div class={styles.page}>
      <Questions
        project={project()}
        base={props.base}
        questions={questions}
        providers={providers.data() ?? []}
        open={open()}
        neverSaved={neverSaved()}
        onEditing={setEditing}
      />
      <Show when={mayChange() && saved() > 0}>
        <Tracking project={project()} base={props.base} revision={questions.data()?.revision ?? 0} providers={providers} isMain={!open()} />
      </Show>
      <CitedPages project={project()} base={props.base} />
      <Prospects project={project()} base={props.base} />
      <Pitches project={project()} base={props.base} />
    </div>
  );
}
