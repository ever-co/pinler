// SPDX-License-Identifier: Apache-2.0
import { safeUrl } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import { omit, Show } from 'solid-js';
import { Icon } from '../icon.tsx';

type AnchorProps = JSX.AnchorHTMLAttributes<HTMLAnchorElement> & { href: string };

const isInsideApp = (address: string) => address.startsWith('/') && !address.startsWith('//');

/**
 * What a link says about the open page. The router marks a link of the exact address by itself, unless the link says
 * something already, and takes its own mark away once the address changes. A link that names `aria-current` therefore
 * always says something, and says it before the router reads its address: "false" is the same as nothing to a reader.
 */
const currentOf = (props: AnchorProps) => ('aria-current' in props ? (props['aria-current'] ?? 'false') : undefined);

/** A link. It moves inside the app for an address of the app and loads every other address in full. */
export function Link(props: AnchorProps) {
  const others = omit(props, 'children', 'aria-current', 'href');
  return (
    <a aria-current={currentOf(props)} href={props.href} {...others} link={isInsideApp(props.href)}>
      {props.children}
    </a>
  );
}

/** A link to a section of the open project. */
export function ProjectLink(props: { base: string; route: string; children: JSX.Element }) {
  return (
    <Link class="text-link" href={`${props.base}/${props.route}`}>
      {props.children}
    </Link>
  );
}

/** Where something was seen. Draws nothing for an address that is no web page. */
export function Source(props: { raw?: string }) {
  return (
    <Show when={safeUrl(props.raw)}>
      {(url) => (
        <a class="source" href={url()} target="_blank" rel="noopener noreferrer" title={url()}>
          {new URL(url()).hostname}
          <Icon name="arrow-up-right" />
        </a>
      )}
    </Show>
  );
}
