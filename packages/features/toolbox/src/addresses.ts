// SPDX-License-Identifier: Apache-2.0

/** What a page of the toolbox names in its address: a tool, a job, a recipe, or the service of a connection. */
export type Named = 'tools' | 'jobs' | 'recipes' | 'connections';

/**
 * A catalog id as a part of an address. Ids are lowercase letters, digits, dashes and dots, and a part of an address
 * takes no dot, so a dot stands there as an underscore, which no id has.
 */
export function partOf(id: string): string {
  return id.replaceAll('.', '_');
}

/** The catalog id a part of an address stands for. */
export function idOf(part: string): string {
  return part.replaceAll('_', '.');
}

/** The address of the page of one tool, job, recipe or connection. */
export function addressOf(base: string, named: Named, id: string): string {
  return `${base}/toolbox/${named}/${partOf(id)}`;
}
