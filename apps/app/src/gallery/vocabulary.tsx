// SPDX-License-Identifier: Apache-2.0
import { Empty, ErrorMessage, Icon, Source, Status } from '@ever-pinler/kit-ui';
import { For } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const states = ['completed', 'ready', 'running', 'queued', 'failed', 'setup required'];

function Panels() {
  return (
    <>
      <section class="panel" aria-labelledby="articles-title">
        <div class="panel-title">
          <h2 id="articles-title">Articles</h2>
          <span class="counter">3</span>
        </div>
        <p>A panel with its title, a counter and a quiet text button.</p>
        <article class="plan-item">
          <div>
            <h3>How to choose a garden hose</h3>
            <p class="muted">Draft · 1,240 words</p>
          </div>
          <div class="actions">
            <button class="text-button" type="button" aria-expanded="false">
              Open
            </button>
          </div>
        </article>
      </section>
      <Specimen name="Empty" classes="empty">
        <Empty title="No article yet">
          <p>Add the article for a headline in the queue. Each one is checked before approval.</p>
        </Empty>
      </Specimen>
    </>
  );
}

function Lists() {
  return (
    <Specimen name="Rows and tables" classes="row-title source table-scroll metadata status">
      <a class="row-title" href="https://directory.example.com/tools" target="_blank" rel="noopener noreferrer">
        Garden tools directory
        <Icon name="arrow-up-right" />
      </a>
      <Source raw="https://www.example.com/guides/hoses" />
      <div class="table-scroll">
        <table>
          <thead>
            <tr>
              <th>Research</th>
              <th>Status</th>
              <th>Started</th>
            </tr>
          </thead>
          <tbody>
            <For each={states}>
              {(state) => (
                <tr>
                  <td>Rank tracking</td>
                  <td>
                    <Status status={state} />
                  </td>
                  <td>14 Dec 2026, 09:00</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
      <dl class="metadata">
        <div>
          <dt>Words</dt>
          <dd>1,240</dd>
        </div>
        <div>
          <dt>Checked</dt>
          <dd>14 Dec 2026</dd>
        </div>
      </dl>
    </Specimen>
  );
}

function Forms() {
  return (
    <section class="panel form-panel" aria-labelledby="form-title">
      <h2 id="form-title">Project details</h2>
      <div class="notice">
        <p>Your request: compare garden hoses</p>
        <p>Check the details, then create the project.</p>
      </div>
      <form onSubmit={(event) => event.preventDefault()}>
        <label>
          Project name
          <input name="name" value="Example Shop" />
        </label>
        <label>
          Meta description <span class="optional">80 of 70 to 160 characters</span>
          <textarea name="description" value="Hoses, reels and nozzles for small gardens." />
        </label>
        <div class="form-row">
          <label>
            Market
            <input name="market" value="US" />
          </label>
          <label>
            Language
            <select name="language">
              <option>en</option>
              <option>de</option>
            </select>
          </label>
        </div>
        <label class="check">
          <input type="checkbox" checked />
          Include sources
        </label>
        <label>
          Site domain
          <input name="domain" placeholder="example.com" aria-invalid="true" />
        </label>
        <p class="notice error" role="alert">
          Enter a domain such as example.com.
        </p>
        <ErrorMessage error={new Error('Choose a market.')} />
        <div class="actions">
          <button class="primary" type="submit">
            Create project
          </button>
        </div>
      </form>
      <details>
        <summary>Show the request</summary>
        <pre>{'{\n  "market": "US",\n  "language": "en"\n}'}</pre>
      </details>
    </section>
  );
}

function Providers() {
  return (
    <Specimen name="Providers and plans" classes="provider-list plan-item provider-heading settings-editor inline-select pager">
      <div class="panel-title">
        <h2>Recommended actions</h2>
        <label class="inline-select">
          Status
          <select>
            <option value="">All statuses</option>
            <option>open</option>
          </select>
        </label>
      </div>
      <div class="provider-list">
        <article class="plan-item provider-row">
          <div class="provider-heading">
            <div>
              <h3>Search provider</h3>
              <p>Reads positions for a keyword and a market.</p>
            </div>
            <Status status="ready" />
          </div>
          <details open>
            <summary>Manage Search provider</summary>
            <div class="settings-editor">
              <label>
                Access key
                <input type="password" value="example-key" />
              </label>
              <button type="button">Save settings</button>
            </div>
          </details>
        </article>
        <article class="plan-item">
          <div>
            <h3>garden hose</h3>
            <p>keyword · Positions · search</p>
          </div>
          <div class="actions">
            <button type="button">Run now</button>
            <button type="button" class="text-button">
              Remove
            </button>
          </div>
        </article>
      </div>
      <div class="pager">
        <button class="quiet" type="button" disabled>
          Previous
        </button>
        <button class="quiet" type="button">
          Next
        </button>
      </div>
    </Specimen>
  );
}

/** Panels, rows, tables, forms, notices and the four shared names, with the old class names. */
export default function VocabularyGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Vocabulary</h1>
          <p>The names every section shares.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/vocabulary" />
        <div class="stack">
          <Panels />
          <Lists />
          <Forms />
          <Providers />
        </div>
      </div>
    </main>
  );
}
