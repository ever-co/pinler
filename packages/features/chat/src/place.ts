// SPDX-License-Identifier: Apache-2.0
/**
 * Where the chat stands and how wide it is.
 *
 * - **closed:** only the launcher in the sidebar.
 * - **left:** a column between the sidebar and the page.
 * - **right:** a column beside the page, on the far side.
 * - **full:** the conversation takes the place of the page.
 *
 * Narrower than two columns, an open chat takes the screen and closing it gives the page back. The browser keeps the
 * choice in cookies the server reads (`@ever-pinler/runtime-web-client`), and the account keeps it too.
 */
import type { PanelPlace } from '@ever-pinler/contract-feature';

/**
 * The width of a docked chat in CSS pixels: one arrow key moves the edge by `step`, Shift by four. Every width is a
 * whole number of steps, so one rule of the style sheet draws each.
 */
export const PANEL_WIDTH = { min: 320, max: 640, default: 400, step: 16 } as const;

const places: readonly PanelPlace[] = ['closed', 'left', 'right', 'full'];

export function isPlace(value: unknown): value is PanelPlace {
  return typeof value === 'string' && (places as readonly string[]).includes(value);
}

/** The widest a docked chat may be in a window this wide: the most, or half the window when less, in whole steps. */
export function widestIn(windowWidth: number): number {
  const half = Math.min(PANEL_WIDTH.max, Math.floor(windowWidth / 2));
  const steps = Math.floor((half - PANEL_WIDTH.min) / PANEL_WIDTH.step);
  return PANEL_WIDTH.min + Math.max(0, steps) * PANEL_WIDTH.step;
}

/** A kept, dragged or typed width at the nearest step inside the bounds; anything that is not a number is the usual one. */
export function clampWidth(width: unknown, windowWidth?: number): number {
  const most = windowWidth === undefined ? PANEL_WIDTH.max : widestIn(windowWidth);
  const wanted = typeof width === 'number' && Number.isFinite(width) ? width : PANEL_WIDTH.default;
  const steps = Math.round((wanted - PANEL_WIDTH.min) / PANEL_WIDTH.step);
  const stepped = PANEL_WIDTH.min + steps * PANEL_WIDTH.step;
  return Math.min(Math.max(stepped, PANEL_WIDTH.min), most);
}

/**
 * Which way the free edge grows: +1 when moving it to the right widens the chat. A chat on the left grows to the right,
 * one on the right to the left; a right-to-left page turns both round.
 */
export function growth(place: PanelPlace, rightToLeft: boolean): number {
  const towardsRight = place === 'left' ? 1 : -1;
  return rightToLeft ? -towardsRight : towardsRight;
}

/** The width a key asks for, or none for a key the edge does not take. */
export function widthForKey(key: string, shift: boolean, grows: number, width: number, widest: number): number | undefined {
  const step = PANEL_WIDTH.step * (shift ? 4 : 1) * grows;
  if (key === 'ArrowRight') return width + step;
  if (key === 'ArrowLeft') return width - step;
  if (key === 'Home') return PANEL_WIDTH.min;
  if (key === 'End') return widest;
  return undefined;
}

/** The next place of the keyboard shortcut: closed opens where the chat stood last, anything else closes. */
export function toggled(place: PanelPlace, last: PanelPlace | undefined): PanelPlace {
  if (place !== 'closed') return 'closed';
  return last && last !== 'closed' ? last : 'right';
}
