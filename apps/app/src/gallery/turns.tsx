// SPDX-License-Identifier: Apache-2.0
import {
  CountBar,
  DoneTurn,
  NamedSwitch,
  type Step,
  StepList,
  type TurnChoices,
  TurnList,
  type TurnProps,
  TurnRow,
} from '@ever-pinler/kit-ui';
import { createSignal, For } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const people = [
  { id: 'mara', name: 'Mara Lind' },
  { id: 'tomas', name: 'Tomas Reyl' },
];

type Waiting = Omit<TurnProps, 'choices'>;

/** One row of each group, in the order a person sees them. */
const waiting: readonly Waiting[] = [
  {
    icon: 'message-square',
    sentence: 'Ines Duarte asks if two teams can share one plan',
    part: 'Inbox',
    when: 'Since yesterday 16:20',
    action: { label: 'Answer', href: '/kit/turns#answer' },
  },
  {
    icon: 'calendar-clock',
    sentence: 'E-mail 2 of Winter trials goes to 214 people tomorrow at 09:00',
    part: 'Campaigns',
    when: 'Until tomorrow 09:00',
    givenTo: 'Mara Lind',
    action: { label: 'Read and approve', href: '/kit/turns#approve' },
  },
  {
    icon: 'cable',
    sentence: 'news@halden.example cannot send yet: one record is missing at your domain',
    part: 'Senders',
    when: 'Since 9 December',
    action: { label: 'See what to add', href: '/kit/turns#record' },
  },
  {
    icon: 'send',
    sentence: 'Send the form of Dev Tools Index yourself',
    part: 'Submissions',
    when: 'Since Monday',
    action: { label: 'Open the form', href: '/kit/turns#form' },
  },
  {
    icon: 'chart-line',
    sentence: 'Three answer engines name a rival for "retry failed jobs", and none of them names you',
    part: 'Research',
    action: { label: 'See what to do', href: '/kit/turns#advice' },
  },
];

const firstDays: readonly Step[] = [
  { name: 'Read your site', state: 'done', line: '14 pages read, 6 things to fix' },
  {
    name: 'Say what you sell',
    state: 'now',
    line: 'Pinler drafted it from your home page. Nothing else is needed.',
    action: (
      <>
        <button type="button">Read the draft</button>
        <button type="button" class="quiet">
          Skip
        </button>
      </>
    ),
  },
  { name: 'Choose the questions to ask', state: 'blocked', line: 'It needs an AI model, which an owner connects.' },
  { name: 'Run your first research', state: 'not_yet', line: 'It needs a research account.' },
];

function Turns() {
  const [said, say] = createSignal('Nothing chosen yet');
  const nameOf = (person: string) => people.find(({ id }) => id === person)?.name;
  const choicesOf = (sentence: string): TurnChoices => ({
    people,
    onPutOff: (until) => say(until === 'tomorrow' ? `Put off to tomorrow: ${sentence}` : `Put off to next week: ${sentence}`),
    onGive: (person) => say(`Given to ${nameOf(person)}: ${sentence}`),
    onNotNeeded: () => say(`Not needed: ${sentence}`),
  });
  return (
    <>
      <Specimen name="Your turn" classes="TurnList, TurnRow">
        <TurnList label="What waits">
          <For each={waiting}>{(row) => <TurnRow {...row} choices={choicesOf(row.sentence)} />}</For>
          <TurnRow
            icon="clipboard-list"
            sentence="Take over the corrections of the profile"
            part="Submissions"
            action={{ label: 'Take over', onAct: () => say('Taken over') }}
            choices={{ ...choicesOf('Take over the corrections of the profile'), people: [] }}
          />
        </TurnList>
        <p role="status" class="muted">
          {said()}
        </p>
      </Specimen>
      <Specimen name="Done today" classes="TurnList, DoneTurn">
        <TurnList label="Done today">
          <DoneTurn sentence="Mail to the editor of Halden Weekly" part="Mentions" how="Approved by Mara Lind at 14:05" />
          <DoneTurn sentence="Send the form of Tool Shelf yourself" part="Submissions" how="Not needed, Tomas Reyl at 11:30" />
        </TurnList>
      </Specimen>
    </>
  );
}

function Counts() {
  const [reached, setReached] = createSignal(231);
  const [singleKeys, setSingleKeys] = createSignal(true);
  return (
    <>
      <Specimen name="Count with a bar" classes="CountBar">
        <CountBar done={reached()} of={2316} what="people have it" />
        <CountBar done={0} of={2316} what="people have it" />
        <CountBar done={2316} of={2316} what="people have it" />
        <div>
          <button type="button" onClick={() => setReached((count) => count + 500)}>
            Send 500 more
          </button>
        </div>
      </Specimen>
      <Specimen name="Switch with a name" classes="NamedSwitch">
        <NamedSwitch
          name="Single keys"
          line="One letter opens a place or moves in a list. They never work while you write."
          on={singleKeys()}
          onSwitch={setSingleKeys}
        />
        <NamedSwitch name="Weekly summary" on={false} disabled onSwitch={() => undefined} />
      </Specimen>
    </>
  );
}

/** What waits for a person, the steps of a path, a count that moves and a switch with its name. */
export default function TurnsAndSteps() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <h1>Your turn and steps</h1>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/turns" />
        <Turns />
        <Specimen name="Steps" classes="StepList">
          <StepList label="First steps" steps={firstDays} />
        </Specimen>
        <Counts />
      </div>
    </main>
  );
}
