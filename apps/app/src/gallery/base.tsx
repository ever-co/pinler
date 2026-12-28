// SPDX-License-Identifier: Apache-2.0
import { Icon } from '@ever-pinler/kit-ui';
import { KitGroups, Specimen } from './groups.tsx';

/** Text, links, buttons and headings as every page draws them, with the old class names. */
export default function BaseGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Base</h1>
          <p>Body text, links, buttons, focus, headings, muted and small text.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/base" />
        <Specimen name="Headings and text" classes="h1 (the title of this page) h2 h3 p muted small">
          <h2>Visibility observations</h2>
          <h3>Answer coverage</h3>
          <p>Shares use samples where the provider reported the signal.</p>
          <span class="muted">Last checked 14 Dec 2026</span>
          <small>Each check costs one request.</small>
          <ol>
            <li>Open the project.</li>
            <li>Start a research.</li>
          </ol>
        </Specimen>
        <Specimen name="Links" classes="a text-link">
          <p>
            Read the <a href="#links">evidence of the run</a> or the <a class="text-link" href="#links">action plan</a>.
          </p>
        </Specimen>
        <Specimen name="Buttons" classes="button primary quiet button-link">
          <div class="pager">
            <button type="button">Run now</button>
            <button type="button" class="primary">
              Create project
            </button>
            <button type="button" class="quiet">
              Previous
            </button>
            <button type="button" disabled>
              Saving…
            </button>
            <button type="button" class="primary" disabled>
              Creating…
            </button>
          </div>
          <div class="pager">
            <a href="#buttons" class="button-link">
              <Icon name="arrow-down-to-line" />
              Download table
            </a>
            <a href="#buttons" class="primary button-link">
              <Icon name="search" />
              New research
            </a>
            <button type="button" class="quiet">
              <Icon name="log-out" />
              Disconnect
            </button>
          </div>
        </Specimen>
        <Specimen name="Icons" classes="svg">
          <div class="pager">
            <Icon name="layers" />
            <Icon name="bell" />
            <Icon name="send" />
          </div>
        </Specimen>
      </div>
    </main>
  );
}
