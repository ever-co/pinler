// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/research.css';
import { NativeSelect } from '@ever-pinler/kit-ui';
import { createSignal } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const periods = [
  { value: '7', label: 'Last 7 days' },
  { value: '30', label: 'Last 30 days' },
  { value: '90', label: 'Last 90 days' },
];

function labelOf(value: string) {
  const period = periods.find((choice) => choice.value === value);
  return period?.label ?? value;
}

function Choices() {
  const [period, setPeriod] = createSignal('30');
  return (
    <Specimen name="Select" classes="select, through NativeSelect">
      <label for="native-period">Reporting period</label>
      <NativeSelect id="native-period" value={period()} choices={periods} onPick={setPeriod} />
      <p class="muted" aria-live="polite">
        Showing {labelOf(period())}.
      </p>
    </Specimen>
  );
}

function Disclosure() {
  return (
    <Specimen name="Details" classes="details, summary, pre">
      <details>
        <summary>Show the recorded answer</summary>
        <pre>{'Example Shop sells garden hoses, reels and nozzles.\nIt ships across the US.'}</pre>
      </details>
    </Specimen>
  );
}

function Lists() {
  return (
    <>
      <Specimen name="Table" classes="table, th, td">
        <div class="table-scroll">
          <table>
            <thead>
              <tr>
                <th scope="col">Keyword</th>
                <th scope="col">Ranked samples</th>
                <th scope="col">Best position</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>garden hose</td>
                <td>3 / 4</td>
                <td>2</td>
              </tr>
              <tr>
                <td>hose reel</td>
                <td>1 / 4</td>
                <td>7</td>
              </tr>
            </tbody>
          </table>
        </div>
      </Specimen>
      <Specimen name="Description list" classes="dl, dt, dd (metadata)">
        <dl class="metadata">
          <div>
            <dt>Market</dt>
            <dd>US</dd>
          </div>
          <div>
            <dt>Language</dt>
            <dd>en</dd>
          </div>
          <div>
            <dt>Site</dt>
            <dd>shop.example.com</dd>
          </div>
        </dl>
      </Specimen>
    </>
  );
}

function Fields() {
  return (
    <>
      <Specimen name="Fieldset" classes="fieldset, legend (schedule-controls)">
        <fieldset class="schedule-controls">
          <legend>Save or repeat</legend>
          <label class="check">
            <input type="checkbox" name="repeat" />
            Repeat every week
          </label>
        </fieldset>
      </Specimen>
      <Specimen name="Text area" classes="textarea">
        <label for="native-brief">Brief</label>
        <textarea id="native-brief" name="brief" rows="3" value="Garden hoses for small yards." />
      </Specimen>
      <Specimen name="Preformatted text" classes="pre">
        <pre>{'{\n  "market": "US",\n  "language": "en"\n}'}</pre>
      </Specimen>
      <Specimen name="Quote" classes="blockquote">
        <blockquote>Example Shop is a good place for garden hoses.</blockquote>
      </Specimen>
    </>
  );
}

/** The browser's own controls, styled by the kit and never wrapped, so a test drives them as a person does. */
export default function NativeGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Native controls</h1>
          <p>Select, details, table, description list, fieldset, text area, preformatted text and quote.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/native" />
        <Choices />
        <Disclosure />
        <Lists />
        <Fields />
      </div>
    </main>
  );
}
