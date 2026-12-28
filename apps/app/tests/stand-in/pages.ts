// SPDX-License-Identifier: Apache-2.0
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { Boot } from '@ever-pinler/runtime-web-client';
import type { PageList } from '@ever-pinler/shell/page-list';

/** The list the build wrote, from the folder of the app or from the server that hands it out. */
export async function readPages(files: string): Promise<PageList> {
  if (!files.startsWith('http://')) return JSON.parse(await readFile(join(files, 'pages.json'), 'utf8'));
  const answer = await fetch(new URL('/pages.json', files));
  return (await answer.json()) as PageList;
}

/** The status of an address: 404 for one that is no page, also when its module is not part of the installation. */
export function statusOf(pathname: string, { pages }: PageList, { modules, modulesOff }: Boot): number {
  const address = pathname === '/' ? pathname : pathname.replace(/\/$/, '');
  const page = pages.find(({ pattern }) => new RegExp(pattern).test(address));
  if (!page) return 404;
  const installed = [...modules, ...modulesOff];
  const isInstalled = (page.needs ?? []).every((module) => installed.includes(module));
  return isInstalled ? 200 : 404;
}
