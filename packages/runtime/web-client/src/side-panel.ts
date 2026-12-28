// SPDX-License-Identifier: Apache-2.0
/**
 * Where the side panel of the frame stands and how wide it is, kept for a year in cookies the server reads: the boot
 * document carries them, so the first frame is the one this browser keeps. The chat also keeps the choice with the
 * account, so it follows a signed-in person to another browser.
 */

export type SidePanelPlace = 'closed' | 'left' | 'right' | 'full';

export interface SidePanelChoice {
  place?: SidePanelPlace;
  width?: number;
}

export const PANEL_PLACE_COOKIE = 'pinler_panel';
export const PANEL_WIDTH_COOKIE = 'pinler_panel_width';

const ONE_YEAR = 60 * 60 * 24 * 365;
const places: readonly string[] = ['closed', 'left', 'right', 'full'];

/** The value of the cookie `name` in a `Cookie` header or `document.cookie`. */
export function cookieValue(cookies: string | undefined, name: string): string | undefined {
  if (!cookies) return undefined;
  for (const part of cookies.split(';')) {
    const at = part.indexOf('=');
    if (at === -1 || part.slice(0, at).trim() !== name) continue;
    return part.slice(at + 1).trim();
  }
  return undefined;
}

/** The choice in these cookies; a value that is none is left out. */
export function sidePanelIn(cookies: string | undefined): SidePanelChoice {
  const place = cookieValue(cookies, PANEL_PLACE_COOKIE);
  const width = cookieValue(cookies, PANEL_WIDTH_COOKIE);
  const choice: SidePanelChoice = {};
  if (place !== undefined && places.includes(place)) choice.place = place as SidePanelPlace;
  if (width !== undefined && /^\d{3}$/.test(width)) choice.width = Number(width);
  return choice;
}

function cookie(name: string, value: string, https: boolean): string {
  const secure = https ? '; Secure' : '';
  return `${name}=${value}; Path=/; Max-Age=${ONE_YEAR}; SameSite=Lax${secure}`;
}

/** The cookies that keep a choice. */
export function sidePanelCookies(choice: SidePanelChoice, https: boolean): string[] {
  const kept: string[] = [];
  if (choice.place) kept.push(cookie(PANEL_PLACE_COOKIE, choice.place, https));
  if (choice.width !== undefined) kept.push(cookie(PANEL_WIDTH_COOKIE, String(Math.round(choice.width)), https));
  return kept;
}

/** The choice this browser keeps. */
export function readSidePanel(): SidePanelChoice {
  return sidePanelIn(document.cookie);
}

/** Keeps a choice in this browser. */
export function keepSidePanel(choice: SidePanelChoice) {
  for (const kept of sidePanelCookies(choice, window.location.protocol === 'https:')) document.cookie = kept;
}
