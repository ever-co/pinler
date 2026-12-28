// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/assistant.css';
import { Icon } from '@ever-pinler/kit-ui';
import { createSignal, For } from 'solid-js';
import { SampleSidebar } from './frame.tsx';
import { KitGroups, Specimen } from './groups.tsx';

const placements = [
  { mode: 'left', label: 'Place on left', icon: 'panel-left' },
  { mode: 'right', label: 'Place on right', icon: 'panel-right' },
  { mode: 'full', label: 'Expand panel', icon: 'maximize' },
] as const;

type Mode = (typeof placements)[number]['mode'] | 'closed';

function pressedState(mode: Mode, current: Mode): 'true' | 'false' {
  if (mode === current) {
    return 'true';
  }
  return 'false';
}

function Placement(props: { mode: Mode; onMode: (mode: Mode) => void }) {
  return (
    <div class="placement" role="group" aria-label="Panel placement">
      <For each={placements}>
        {(item) => (
          <button
            type="button"
            aria-label={item.label}
            title={item.label}
            aria-pressed={pressedState(item.mode, props.mode)}
            onClick={() => props.onMode(item.mode)}
          >
            <Icon name={item.icon} />
          </button>
        )}
      </For>
      <button type="button" aria-label="Close Ever SI" title="Close Ever SI" onClick={() => props.onMode('closed')}>
        <Icon name="x" />
      </button>
    </div>
  );
}

function ResearchCommand() {
  return (
    <div class="assistant-research">
      <section class="stack" aria-label="Research run estimate">
        <h4>Search provider · Positions</h4>
        <p class="notice">This run reads 1 keyword in 1 market.</p>
        <details open>
          <summary>Review inputs</summary>
          <dl class="review-inputs">
            <div>
              <dt>Keyword</dt>
              <dd>garden hose</dd>
            </div>
            <div>
              <dt>Market</dt>
              <dd>US</dd>
            </div>
          </dl>
        </details>
        <div class="actions">
          <button type="button" class="primary">
            Confirm research run
          </button>
          <button type="button">Change inputs</button>
        </div>
      </section>
    </div>
  );
}

function Panel(props: { mode: Mode; onMode: (mode: Mode) => void }) {
  return (
    <aside id="ever-si-panel" class="assistant-panel" aria-label="Ever SI" hidden={props.mode === 'closed'}>
      <div class="assistant-top">
        <h2 tabindex="-1">Ever SI</h2>
        <Placement mode={props.mode} onMode={props.onMode} />
      </div>
      <p class="muted">Temporary project chat. Reloading clears this conversation.</p>
      <div class="assistant-turns" role="log" aria-label="Conversation">
        <section class="turn">
          <p class="turn-question">Which pages lost positions this week?</p>
          <h3>Ever SI</h3>
          <p class="turn-answer">Two pages dropped below position 10.{'\n'}Both are guides about hoses.</p>
          <ResearchCommand />
          <ul>
            <li>
              <a href="#runs">Rank tracking, 14 Dec 2026</a>
            </li>
          </ul>
        </section>
      </div>
      <div class="assistant-tools">
        <h3>Project research</h3>
        <div class="assistant-prompts">
          <button type="button">Check rankings</button>
          <button type="button">Find citations</button>
        </div>
      </div>
      <form onSubmit={(event) => event.preventDefault()}>
        <label>
          Find text in recent evidence
          <textarea rows={2} />
        </label>
        <button class="primary" type="submit">
          Find evidence
        </button>
      </form>
      <p class="assistant-availability">No workspace model configured. Company context is unavailable in this installation.</p>
      <details class="assistant-model-setup">
        <summary>Set up a workspace model</summary>
        <p>Give your operator this workspace reference to enable natural-language research questions.</p>
        <code>workspace-example-0001</code>
      </details>
      <button type="button" class="quiet">
        Clear conversation
      </button>
    </aside>
  );
}

/** The chat beside the page, loaded with assistant.css. Its buttons move it, as in the app. */
export default function AssistantGroup() {
  const [mode, setMode] = createSignal<Mode>('right');
  const isOpen = () => mode() !== 'closed';
  return (
    <div class={`app-shell chat-${mode()}`}>
      <SampleSidebar chatOpen={isOpen()} onChat={() => setMode('right')} />
      <Panel mode={mode()} onMode={setMode} />
      <main id="content" class="content" data-kit-gallery>
        <header class="page-heading">
          <div>
            <h1>Chat</h1>
            <p>The chat beside the page. Its buttons place it on the left, on the right, over the page, or close it.</p>
          </div>
        </header>
        <div class="section-content">
          <KitGroups current="/kit/assistant" />
          <Specimen
            name="Panel"
            classes="assistant-panel placement assistant-turns turn assistant-tools chat-left chat-right chat-full chat-closed"
          >
            <p>The panel sits beside this page.</p>
          </Specimen>
        </div>
      </main>
    </div>
  );
}
