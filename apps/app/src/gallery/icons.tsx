// SPDX-License-Identifier: Apache-2.0
import { Icon, iconNames } from '@ever-pinler/kit-ui';
import { For } from 'solid-js';
import { KitGroups } from './groups.tsx';

/** Every drawing of the kit with its name, at the size a text line gives it. */
export default function IconsGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Icons</h1>
          <p>The {iconNames.length} drawings of the kit: the 33 of the old app and the one of Settings.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/icons" />
        <section class="panel" aria-labelledby="icons-heading">
          <h2 id="icons-heading" class="panel-title">
            Drawings
          </h2>
          <dl class="metadata">
            <For each={iconNames}>
              {(name) => (
                <div>
                  <dt>{name}</dt>
                  <dd>
                    <Icon name={name} />
                  </dd>
                </div>
              )}
            </For>
          </dl>
        </section>
      </div>
    </main>
  );
}
