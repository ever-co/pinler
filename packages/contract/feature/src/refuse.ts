// SPDX-License-Identifier: Apache-2.0
import type { Feature } from './feature.ts';

export function refuse(feature: Feature, reason: string): never {
  throw new Error(`The feature "${feature.id}" cannot be added: ${reason}`);
}

export type Take = (name: string, feature: Feature) => void;

/** Remembers who took a name first and refuses the second one. */
export function takenNames(kind: string): Take {
  const owners = new Map<string, Feature>();
  return (name, feature) => {
    const owner = owners.get(name);
    if (owner) refuse(feature, `${kind} "${name}" belongs to "${owner.id}" already.`);
    owners.set(name, feature);
  };
}
