// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/research.css';
import { Source } from '@ever-pinler/kit-ui';
import { KitGroups, Specimen } from './groups.tsx';

function Dashboard() {
  return (
    <>
      <div class="period-picker">
        <label>
          Reporting period
          <select>
            <option value="7">Last 7 days</option>
            <option value="30" selected>
              Last 30 days
            </option>
          </select>
        </label>
      </div>
      <section class="summary-band">
        <div>
          <span>Research runs</span>
          <strong>35</strong>
        </div>
        <div>
          <span>Completed</span>
          <strong>34</strong>
        </div>
        <div>
          <span>Active schedules</span>
          <strong>1</strong>
        </div>
        <div>
          <span>Open actions</span>
          <strong>26</strong>
        </div>
      </section>
      <section class="panel site-authority">
        <div class="panel-title">
          <h2>Site authority</h2>
          <a class="text-link" href="#research">
            Measure backlinks
          </a>
        </div>
        <section class="summary-band">
          <div>
            <span>Referring domains</span>
            <strong>48</strong>
          </div>
        </section>
        <p>Measured 14 Dec 2026 from the backlinks of example.com.</p>
      </section>
      <section class="panel signals">
        <div class="panel-title">
          <h2>Visibility observations</h2>
        </div>
        <h3>Answer coverage</h3>
        <div class="table-scroll">
          <table>
            <tbody>
              <tr>
                <td>Chat assistant</td>
                <td>
                  <span class="share">
                    <span>3 / 4</span>
                    <span class="share-track" aria-hidden="true">
                      <i class="w-3/4" />
                    </span>
                  </span>
                </td>
                <td class="date">14 Dec 2026, 09:00</td>
                <td class="compare-value">5 → 3</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
}

function Evidence() {
  return (
    <div class="evidence">
      <section class="panel">
        <h2>Recommendations</h2>
        <ol class="recommendations">
          <li>
            <h3>Answer the question about hose length</h3>
            <p>Two answers name a rival for this question.</p>
            <div class="evidence-links">
              <a href="#run-example-observation-0">Evidence 1</a>
              <a href="#run-example-observation-1">Evidence 2</a>
            </div>
          </li>
        </ol>
      </section>
      <section class="panel">
        <label class="filter-label">
          Kind
          <select>
            <option value="">All kinds</option>
            <option>citation</option>
          </select>
        </label>
        <ol class="observations">
          <li id="run-example-observation-0" tabindex="-1">
            <div class="obs-index">1</div>
            <div class="obs-content">
              <div class="obs-header">
                <h3>garden hose length</h3>
                <span class="kind">keyword</span>
              </div>
              <p class="obs-value">Search volume · 2,400</p>
              <Source raw="https://www.example.com/hoses" />
              <details>
                <summary>Observation details</summary>
                <pre>{'{\n  "position": 4\n}'}</pre>
              </details>
            </div>
          </li>
        </ol>
      </section>
    </div>
  );
}

function Settings() {
  return (
    <Specimen name="Settings and forms of research" classes="schedule-controls settings-activation property-picker action-form">
      <fieldset class="schedule-controls">
        <legend>Save or repeat</legend>
        <label class="check">
          <input type="checkbox" checked />
          Save to watchlist
        </label>
      </fieldset>
      <div class="settings-editor">
        <div class="settings-activation">
          <p>Enabled for this workspace</p>
          <button type="button">Disable provider</button>
        </div>
        <div class="property-picker">
          <button type="button">List accessible properties</button>
        </div>
      </div>
      <form class="action-form" onSubmit={(event) => event.preventDefault()}>
        <div class="form-row">
          <label>
            Priority
            <select name="priority">
              <option>high</option>
            </select>
          </label>
          <label>
            Status
            <select name="status">
              <option>open</option>
            </select>
          </label>
        </div>
        <button type="submit" class="primary">
          Save action
        </button>
      </form>
    </Specimen>
  );
}

/** The names of research, runs and the overview, loaded with the screens that use them. */
export default function ResearchGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Research</h1>
          <p>Loaded on demand with research.css.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/research" />
        <Dashboard />
        <Evidence />
        <Settings />
      </div>
    </main>
  );
}
