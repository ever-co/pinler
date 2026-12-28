// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { Icon, type IconName } from '../icon.tsx';
import { text } from '../texts/texts.ts';

/** Says that there is nothing here yet, and what to do about it. The icon names what will stand here. */
export function Empty(props: { title: string; icon?: IconName; children?: JSX.Element }) {
  return (
    <section class="empty">
      <span class="empty-mark">
        <Icon name={props.icon ?? 'layers'} />
      </span>
      <h3>{props.title}</h3>
      {props.children}
    </section>
  );
}

/** In place of the button that starts the first one, for somebody who may not. `missing` says what is not there yet. */
export function WhoCanChange(props: { role: 'editor' | 'owner'; missing?: string }) {
  const who = () => text(props.role === 'owner' ? 'ownersChange' : 'editorsChange');
  return <p>{props.missing ? `${props.missing} ${who()}` : who()}</p>;
}
