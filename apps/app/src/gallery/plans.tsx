// SPDX-License-Identifier: Apache-2.0
import {
  createPlanDraft,
  Dialog,
  Field,
  type PlanChange,
  PlanEditor,
  PlanList,
  type PlanState,
  type PlanStep,
} from '@ever-pinler/kit-ui';
import { createSignal, For } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

/** What a step of this made-up plan is before somebody counts it: how many at most, and the most for one of them. */
interface Raw {
  id: string;
  name: string;
  part: string;
  change: PlanChange;
  leaves?: string;
  atMost: number;
  /** In hundredths of a dollar. */
  each: number;
}

const service = 'the model Aster 2 at Halden AI';
const answers: readonly Raw[] = [
  {
    id: 'questions',
    name: 'Read the conversations in support@ without an answer since Friday',
    part: 'Inbox',
    change: 'nothing',
    leaves: `The questions, without names and addresses, to ${service}`,
    atMost: 20,
    each: 0.1,
  },
  { id: 'pages', name: 'Read the pages that could hold the answer', part: 'Your site', change: 'nothing', atMost: 10, each: 0.5 },
  {
    id: 'drafts',
    name: 'Write a draft for each question',
    part: 'Inbox',
    change: {
      what: 'Up to 12 drafts in the inbox',
      undo: 'Takes back every draft nobody has changed or sent',
    },
    leaves: `The question and your pages, to ${service}`,
    atMost: 12,
    each: 5,
  },
  {
    id: 'places',
    name: 'Ask a search service who else answers these questions',
    part: 'Toolbox',
    change: { what: 'One list of up to 5 pages', undo: 'Deletes the list. The money is spent, and the service keeps the question' },
    leaves: 'Up to 5 questions in general words, to Findwell',
    atMost: 5,
    each: 1.6,
  },
  { id: 'read', name: 'You read the drafts and send them', part: 'You', change: 'yours', atMost: 1, each: 0 },
];

const money = (cents: number) => `${(cents / 100).toFixed(2)} USD`;
const mostOf = (step: Raw) => step.atMost * step.each;
const asStep = (step: Raw): PlanStep => ({
  ...step,
  name: step.each > 0 ? `${step.name}, up to ${step.atMost}` : step.name,
  cost: step.each > 0 ? `up to ${money(mostOf(step))}` : undefined,
});
const sumOf = (steps: readonly Raw[]) => `At most ${money(steps.reduce((sum, step) => sum + mostOf(step), 0))}. 3.88 USD are left this month.`;
const doneWhen = 'Done when every question from this week has a draft or a reason why not.';

function ProposedPlan() {
  return (
    <PlanList
      label="Proposed plan"
      steps={answers.map(asStep)}
      sum={sumOf(answers)}
      notes={[doneWhen]}
      actions={
        <>
          <button type="button" class="primary">
            Start
          </button>
          <button type="button">Change</button>
          <button type="button" class="quiet">
            Not now
          </button>
        </>
      }
    />
  );
}

const more: readonly Raw[] = [
  { id: 'gaps', name: 'Say what your pages do not answer', part: 'Assistant', change: 'nothing', atMost: 1, each: 3 },
  {
    id: 'article',
    name: 'Write a plan for one article about it',
    part: 'Content',
    change: { what: 'One article in the plan', undo: 'Deletes it while nobody has worked on it' },
    atMost: 1,
    each: 8,
  },
];

/** The fields of one step. A value counts when the person leaves the field, so each is one change to take back. */
function StepFields(props: { step: Raw; onChange: (values: Partial<Raw>) => void; onClose: () => void }) {
  return (
    <>
      <Field label="What to do">
        {(control) => (
          <input
            id={control.id}
            type="text"
            value={props.step.name}
            maxlength={200}
            onChange={(event) => props.onChange({ name: event.currentTarget.value })}
          />
        )}
      </Field>
      <Field label="How many at most" help="Fewer cost less.">
        {(control) => (
          <input
            id={control.id}
            type="number"
            min={1}
            max={50}
            value={props.step.atMost}
            aria-describedby={control.describedBy}
            onChange={(event) => props.onChange({ atMost: Number(event.currentTarget.value) })}
          />
        )}
      </Field>
      <div>
        <button type="button" onClick={() => props.onClose()}>
          Done
        </button>
      </div>
    </>
  );
}

function ChangedPlan() {
  const draft = createPlanDraft<Raw>(answers);
  const [addsBehind, setAddsBehind] = createSignal<string>();
  const [isAdding, setAdding] = createSignal(false);
  const needsQuestions = (step: Raw, place: number) => {
    const questions = draft.steps().findIndex(({ id }) => id === 'questions');
    const isMissing = questions === -1 || questions > place;
    return step.id === 'drafts' && isMissing ? 'This step needs the conversations of a step before it.' : undefined;
  };
  const steps = () => draft.steps().map((step, place) => ({ ...asStep(step), problem: needsQuestions(step, place) }));
  const rawOf = (id: string) => draft.steps().find((step) => step.id === id);
  function add(step: Raw) {
    setAdding(false);
    draft.add(step, addsBehind());
  }
  return (
    <>
      <PlanEditor
        label="Changed plan"
        steps={steps()}
        sum={sumOf(draft.steps())}
        notes={[doneWhen]}
        form={(step, close) => (
          <StepFields
            step={rawOf(step().id) ?? (answers[0] as Raw)}
            onChange={(values) => draft.change(step().id, values)}
            onClose={close}
          />
        )}
        onMove={draft.move}
        onTakeOut={draft.takeOut}
        onAdd={(behind) => {
          setAddsBehind(behind);
          setAdding(true);
        }}
        onUndo={draft.canUndo() ? draft.undo : undefined}
        actions={
          <>
            <button type="button" class="primary" disabled={steps().some((step) => step.problem)}>
              Approve this plan
            </button>
            <button type="button" class="quiet">
              Cancel
            </button>
          </>
        }
      />
      <Dialog title="Add a step" closeLabel="Close" open={isAdding()} onOpenChange={setAdding}>
        <div class="stack">
          <For each={more.filter((step) => !rawOf(step.id))}>
            {(step) => (
              <button type="button" onClick={() => add(step)}>
                {step.name}
              </button>
            )}
          </For>
        </div>
      </Dialog>
    </>
  );
}

const spent = ['0.01 USD', '0.03 USD', '0.41 USD', '0.05 USD'];
const afterPresses: readonly (readonly PlanState[])[] = [
  ['done', 'working', 'not_started', 'not_started', 'not_started'],
  ['done', 'done', 'working', 'not_started', 'not_started'],
  ['done', 'done', 'done', 'failed', 'waits'],
];

function RunningPlan() {
  const [presses, setPresses] = createSignal(0);
  const states = () => afterPresses[Math.min(presses(), 2)] ?? [];
  const steps = () =>
    answers.map((raw, place): PlanStep => {
      const step = { ...asStep(raw), state: states()[place] };
      return step.state === 'done' ? { ...step, cost: spent[place] } : step;
    });
  return (
    <PlanList
      label="Running plan"
      steps={steps()}
      sum="0.04 of at most 0.75 USD"
      notes={['It reads your pages now.']}
      actions={
        <>
          <button type="button" onClick={() => setPresses((count) => count + 1)}>
            Let it work
          </button>
          <button type="button">Pause</button>
          <button type="button">Stop</button>
        </>
      }
    />
  );
}

const finished: readonly PlanStep[] = [
  { id: 'questions', name: 'Read 15 conversations without an answer', part: 'Inbox', change: 'nothing', state: 'done', cost: '0.01 USD' },
  {
    id: 'drafts',
    name: 'Wrote 12 drafts',
    part: 'Inbox',
    change: { what: '12 drafts in the inbox', undo: '10 can be taken back. 2 stay: Lena Brandt sent one and changed one' },
    state: 'done',
    cost: '0.41 USD',
    action: (
      <>
        <button type="button">Open them</button>
        <button type="button">Undo</button>
      </>
    ),
  },
  { id: 'gaps', name: 'Say what your pages do not answer', part: 'Assistant', change: 'nothing', state: 'left_out' },
  {
    id: 'places',
    name: 'Ask a search service who else answers these questions',
    part: 'Toolbox',
    change: 'nothing',
    state: 'failed',
    problem: 'Findwell did not answer. The rest is not touched by it.',
    action: <button type="button">Try this step again</button>,
  },
  { id: 'read', name: 'You read the drafts and send them', part: 'You', change: 'yours', state: 'waits' },
];

const longWords = [
  'Read every page about opening hours, prices and parking in Porto, Lisbon and Donaudampfschifffahrtsgesellschaft',
  'Compare them with www.a-very-long-address-that-never-ends.example/prices/children/and/their/parents',
];
const twenty = Array.from({ length: 20 }, (_none, place): PlanStep => {
  const makes = place % 3 === 2;
  return {
    id: `step-${place}`,
    name: longWords[place % 2] ?? '',
    part: 'Your site',
    change: makes ? { what: `List ${place + 1} with up to 50 places`, undo: 'Deletes the list' } : 'nothing',
    cost: `up to ${money(place + 1)}`,
  };
});

/** A plan before the yes, while a person changes it, while it runs, when it is over, and the longest there is. */
export default function Plans() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <h1>Plans</h1>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/plans" />
        <Specimen name="Plan that waits for a yes" classes="PlanList">
          <ProposedPlan />
        </Specimen>
        <Specimen name="Plan a person changes" classes="PlanEditor, createPlanDraft">
          <ChangedPlan />
        </Specimen>
        <Specimen name="Plan that runs" classes="PlanList">
          <RunningPlan />
        </Specimen>
        <Specimen name="Plan that is over" classes="PlanList">
          <PlanList label="Finished plan" steps={finished} sum="0.47 of at most 0.75 USD" />
        </Specimen>
        <Specimen name="Plan with 20 steps" classes="PlanList">
          <PlanList label="Long plan" steps={twenty} sum={`At most ${money(210)}. 3.88 USD are left this month.`} />
        </Specimen>
      </div>
    </main>
  );
}
