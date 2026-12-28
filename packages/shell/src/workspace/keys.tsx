// SPDX-License-Identifier: Apache-2.0
// Single keys: "g" and a letter opens a place, "j" and "k" move in a list that declares its rows, and "?" says what
// works on the open page. A person can switch them off in Preferences. Ctrl K and Ctrl / are no single keys and stay.
import { labelOf } from '@ever-pinler/contract-feature';
import { Dialog, keysOfRow, rowsIn } from '@ever-pinler/kit-ui';
import { useNavigate } from '@solidjs/router';
import { createMemo, createSignal, For, onSettled, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { singleKeys } from './kept.ts';
import { createKeyReader, isTaken, type KeyMeaning, keyPlaces, singleKey } from './keys.ts';
import styles from './keys.module.css';
import type { Workspace } from './state.ts';

const openPage = () => document.getElementById('content');
const pageRows = () => rowsIn(openPage() ?? document);
const openRow = () => pageRows().find((row) => row.contains(document.activeElement));

function moveInList(step: 1 | -1): boolean {
  const rows = pageRows();
  if (rows.length === 0) return false;
  const open = openRow();
  const from = open ? rows.indexOf(open) : -1;
  const to = from === -1 ? 0 : Math.min(Math.max(from + step, 0), rows.length - 1);
  rows[to]?.focus();
  return true;
}

/** What a key does in the row that has the focus. Enter follows its link, and never presses a button. */
function actInRow(key: string): boolean {
  const row = openRow();
  if (!row) return false;
  const { answer, close, putOff } = keysOfRow(row);
  const link = row === document.activeElement ? row.querySelector<HTMLAnchorElement>('a[href]') : null;
  const act = { Enter: link ? () => link.click() : undefined, a: answer, e: close, s: putOff }[key];
  act?.();
  return act !== undefined;
}

export function createKeys(workspace: Workspace) {
  const session = useSession();
  const navigate = useNavigate();
  const [listed, setListed] = createSignal(false);
  const read = createKeyReader();
  let wasInPanel = false;

  function goTo(letter: string) {
    if (!workspace.project()) return;
    const place = keyPlaces(session.areas()).find((one) => one.letter === letter);
    if (place) navigate(`${workspace.base()}${place.address}`);
  }
  /** True when the key had a meaning here, and the browser does nothing else with it. */
  function follow(meaning: KeyMeaning): boolean {
    if (meaning.asks === 'next') return moveInList(1);
    if (meaning.asks === 'previous') return moveInList(-1);
    if (meaning.asks === 'row') return actInRow(meaning.key);
    if (meaning.asks === 'place') goTo(meaning.letter);
    if (meaning.asks === 'keys') setListed(true);
    return true;
  }
  function sidePanel() {
    const panel = session.features().sidePanel;
    return panel ? document.getElementById(panel.entry.elementId) : null;
  }
  onSettled(() => {
    function onKey(event: KeyboardEvent) {
      const key = singleKeys() ? singleKey(event) : undefined;
      if (key === undefined || isTaken(event.target, { panel: sidePanel(), wasInPanel, page: openPage() })) return;
      if (follow(read(key, event.timeStamp))) event.preventDefault();
    }
    function onPlace({ target }: Event) {
      wasInPanel = target instanceof Node && (sidePanel()?.contains(target) ?? false);
    }
    document.addEventListener('keydown', onKey);
    // Before the page hears of a press, since the button that is pressed can be gone after it.
    document.addEventListener('pointerdown', onPlace, { capture: true });
    document.addEventListener('focusin', onPlace, { capture: true });
    return () => {
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('pointerdown', onPlace, { capture: true });
      document.removeEventListener('focusin', onPlace, { capture: true });
    };
  });
  return { listed, setListed };
}

interface KeyLine {
  keys: readonly string[];
  does: string;
}

function Lines(props: { title: string; lines: readonly KeyLine[] }) {
  return (
    <Show when={props.lines.length > 0}>
      <section>
        <h3>{props.title}</h3>
        <dl class={styles.lines}>
          <For each={props.lines}>
            {(line) => (
              <div>
                <dt>{line.does}</dt>
                <dd>
                  <For each={line.keys}>{(key) => <kbd>{key}</kbd>}</For>
                </dd>
              </div>
            )}
          </For>
        </dl>
      </section>
    </Show>
  );
}

/** The keys that work on the open page. */
function KeyLists(props: { workspace: Workspace; isApple: boolean }) {
  const session = useSession();
  const isInProject = () => props.workspace.project() !== undefined;
  const everywhere = createMemo((): KeyLine[] => {
    const held = props.isApple ? '⌘' : 'Ctrl';
    const panel = isInProject() ? session.features().sidePanel : undefined;
    return [
      { keys: [held, 'K'], does: text('searchTitle') },
      ...(panel ? [{ keys: [held, '/'], does: text('keyPanel', { panel: labelOf(panel.feature, panel.entry.label) }) }] : []),
      ...(singleKeys() ? [{ keys: ['?'], does: text('keyList') }] : []),
    ];
  });
  const places = createMemo((): KeyLine[] => {
    if (!singleKeys() || !isInProject()) return [];
    return keyPlaces(session.areas()).map(({ letter, name }) => ({ keys: ['g', letter], does: name }));
  });
  // The rows of the page behind the dialog do not change while it is open.
  const rows = pageRows().map(keysOfRow);
  const inList = createMemo((): KeyLine[] => {
    if (!singleKeys() || rows.length === 0) return [];
    return [
      { keys: ['j'], does: text('keyNext') },
      { keys: ['k'], does: text('keyPrevious') },
      { keys: ['Enter'], does: text('keyOpen') },
      ...(rows.some(({ answer }) => answer) ? [{ keys: ['a'], does: text('keyAnswer') }] : []),
      ...(rows.some(({ close }) => close) ? [{ keys: ['e'], does: text('keyClose') }] : []),
      ...(rows.some(({ putOff }) => putOff) ? [{ keys: ['s'], does: text('keyPutOff') }] : []),
    ];
  });
  return (
    <div class={styles.lists}>
      <Lines title={text('keysEverywhere')} lines={everywhere()} />
      <Lines title={text('keysPlaces')} lines={places()} />
      <Lines title={text('keysInList')} lines={inList()} />
      <p>{text(singleKeys() ? 'keysOn' : 'keysOff')}</p>
    </div>
  );
}

export function KeyDialog(props: { workspace: Workspace; isApple: boolean; open: boolean; onOpenChange: (open: boolean) => void }) {
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange} title={text('keys')} closeLabel={text('keysClose')}>
      <KeyLists workspace={props.workspace} isApple={props.isApple} />
    </Dialog>
  );
}
