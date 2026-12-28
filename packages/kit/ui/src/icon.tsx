// SPDX-License-Identifier: Apache-2.0
import { type IconName, iconPaths } from './icon-paths.ts';

export type { IconName } from './icon-paths.ts';

/** A drawing beside a text. It says nothing on its own, so screen readers pass over it. */
export function Icon(props: { name: IconName; class?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class={props.class}
    >
      <path d={iconPaths[props.name]} />
    </svg>
  );
}

/** Every drawing of the kit, by name. */
export const iconNames = Object.keys(iconPaths) as IconName[];
