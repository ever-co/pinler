// SPDX-License-Identifier: Apache-2.0

interface StatusProps {
  /** A state as the server names it. Completed, ready, queued, running and failed have a colour of their own. */
  status: string;
  /** What a person reads instead of the name. */
  label?: string;
}

/** A state with a dot in its colour. */
export function Status(props: StatusProps) {
  return (
    <span class={`status status-${props.status}`}>
      <span aria-hidden="true" />
      {props.label ?? props.status}
    </span>
  );
}
