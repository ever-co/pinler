// SPDX-License-Identifier: Apache-2.0
/** Which plan of the destination the person takes for an entry. Pinler keeps the choice and pays for none. */
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { chooseSubmissionPlan, type DestinationSummary, type SubmissionDetail } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { closedStates } from './labels.ts';
import { Picked } from './parts.tsx';
import { isPaid, planLine } from './price.ts';
import styles from './submissions.module.css';
import { readDestination } from './terms.tsx';
import { text } from './texts/texts.ts';

interface PlanChoiceProps {
  project: string;
  item: SubmissionDetail;
  destination: Pick<DestinationSummary, 'id' | 'name'>;
  onChanged: () => Promise<void>;
}

export function PlanChoice(props: PlanChoiceProps) {
  const mayChange = createMayChange();
  const found = readDestination(() => props.destination.id);
  const plans = () => found.data()?.terms.plans ?? [];
  const isOpen = () => !closedStates.includes(props.item.state);
  // One plan leaves nothing to pick.
  const isShown = () => isOpen() && found.data() !== undefined && (plans().length > 1 || Boolean(props.item.plan));
  const lost = () => (plans().some(({ name }) => name === props.item.plan) ? null : props.item.plan);
  const choose = mutation({
    run: (plan: string | null) => chooseSubmissionPlan({ path: { id: props.project, submissionId: props.item.id }, body: { plan } }),
    onDone: () => props.onChanged(),
  });
  return (
    <Show when={isShown()}>
      <Show when={mayChange()} fallback={<Picked label={text('planYours')} value={props.item.plan} />}>
        <div class={styles.followed}>
          <label class={styles.section}>
            {text('planYours')}
            <select
              value={props.item.plan ?? ''}
              disabled={choose.working()}
              onChange={(event) => choose.start(event.currentTarget.value || null)}
            >
              <option value="">{text('planNone')}</option>
              <For each={plans()}>{(plan) => <option value={plan.name}>{planLine(plan)}</option>}</For>
              <Show when={lost()}>{(plan) => <option value={plan()}>{text('planLost', { plan: plan() })}</option>}</Show>
            </select>
          </label>
          <Show when={isPaid(plans(), props.item.plan)}>
            <p class={styles.muted}>{text('planPaid', { destination: props.destination.name })}</p>
          </Show>
          <ErrorMessage error={choose.error()} />
        </div>
      </Show>
    </Show>
  );
}
