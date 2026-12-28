// SPDX-License-Identifier: Apache-2.0
// The Ever apps the App Launcher lists: the same list, order and lines in every Ever app. Ever Pinler, this app, is
// marked as here and is not a link. The addresses come from the installation (`everApps` in the boot document), so an
// installation that names none shows no launcher, and one that names no Ever Platform shows no "Add". Ported from
// Ever Platform (`ever-co/platform`, `packages/shell/app-shell/src/ever-apps.ts` at 26429b81).
import type { text } from '../texts/texts.ts';

type TextKey = Parameters<typeof text>[0];

export const everApps = [
  { id: 'platform', name: 'everPlatform', logo: '/ever-apps/platform.svg', line: 'appPlatform' },
  { id: 'works', name: 'everWorks', logo: '/ever-apps/works.svg', line: 'appWorks' },
  { id: 'teams', name: 'everTeams', logo: '/ever-apps/teams.svg', line: 'appTeams' },
  { id: 'gauzy', name: 'everGauzy', logo: '/ever-apps/gauzy.svg', line: 'appGauzy' },
  { id: 'rec', name: 'everRec', logo: '/ever-apps/rec.svg', line: 'appRec' },
  { id: 'traduora', name: 'everTraduora', logo: '/ever-apps/traduora.png', line: 'appTraduora' },
  { id: 'demand', name: 'everDemand', logo: '/ever-apps/demand.svg', line: 'appDemand' },
  { id: 'tech', name: 'everTech', logo: '/ever-apps/tech.svg', line: 'appTech' },
  { id: 'pinler', name: 'product', logo: '/ever-apps/pinler.svg', line: 'appPinler' },
] as const satisfies readonly { id: string; name: TextKey; logo: string; line: TextKey }[];

export type EverAppId = (typeof everApps)[number]['id'];

export const currentApp: EverAppId = 'pinler';

export interface EverAppRow {
  id: EverAppId;
  name: (typeof everApps)[number]['name'];
  logo: string;
  line: (typeof everApps)[number]['line'];
  /** Absent for this app. */
  href?: string;
  current: boolean;
}

const safeLink = /^https?:\/\/[^\s/?#@]+(?:[/?#]\S*)?$/i;

function linkOf(links: Readonly<Record<string, string>>, id: string) {
  const link = Object.hasOwn(links, id) ? links[id] : undefined;
  if (typeof link !== 'string' || !safeLink.test(link)) return undefined;
  return link;
}

/** The rows of the launcher, or nothing when the installation links to no other Ever app. */
export function everAppRows(links: Readonly<Record<string, string>> | undefined): EverAppRow[] | undefined {
  if (!links) return undefined;
  const rows = everApps.flatMap((app): EverAppRow[] => {
    const current = app.id === currentApp;
    const href = current ? undefined : linkOf(links, app.id);
    if (!current && !href) return [];
    return [{ id: app.id, name: app.name, logo: app.logo, line: app.line, href, current }];
  });
  if (!rows.some((row) => !row.current)) return undefined;
  return rows;
}

/** Where "Add" leads: adding an app in Ever Platform, when the installation links to it. */
export function addAppHref(links: Readonly<Record<string, string>> | undefined): string | undefined {
  const platform = links ? linkOf(links, 'platform') : undefined;
  if (!platform) return undefined;
  const address = new URL(platform);
  address.pathname = `${address.pathname.replace(/\/$/, '')}/apps`;
  address.search = '?add=app';
  return address.toString();
}
