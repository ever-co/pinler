// SPDX-License-Identifier: Apache-2.0
import { call } from '@ever-pinler/runtime-api-client';

export type WorkspaceRole = 'owner' | 'editor' | 'viewer';

export interface Member {
  role: WorkspaceRole;
}

export interface DemoRole {
  id: string;
  label: string;
}

export interface SignIn {
  methods: { everId: boolean; emailPassword: boolean; magicLink: boolean; social: string[] };
  legal: { terms?: string; privacy?: string };
  demoRoles: DemoRole[];
  /** This installation has one owner, whom a one-time address signs in. It has no sign-in form. */
  launchAddress?: boolean;
}

/** What the server knows about this browser before the first screen. It never holds a key. */
export interface Boot {
  /** `local` is the one owner of an installation on their own computer. */
  session: 'none' | 'key' | 'account' | 'local';
  /** The workspace the page is opened in. Nothing without a session. */
  workspace?: string;
  member?: Member;
  /** A person who works without an account, and when that ends. */
  visitor?: { expiresAt: string };
  /** What this person did without an account is still being moved into their workspace. */
  movingIn?: boolean;
  demo?: { role: string; resetHours: number; signUpUrl: string };
  signIn: SignIn;
  sourceOffer: boolean;
  /** The modules and plugins switched on for this workspace. */
  modules: string[];
  /** Those this installation has and this workspace switched off. What the operator left out is in neither list. */
  modulesOff: string[];
  /** Where this browser keeps the side panel of the frame. */
  panel?: { place?: 'closed' | 'left' | 'right' | 'full'; width?: number };
  /** The addresses of the other Ever apps, by id, where the installation links to them. Without any: no launcher. */
  everApps?: Record<string, string>;
}

const elementId = 'pinler-boot';

// The server may write the document into the entry page. It counts once: later reads ask the server.
function takeFromPage(): Boot | null {
  const element = document.getElementById(elementId);
  if (!element) return null;
  const boot = JSON.parse(element.textContent || 'null') as Boot | null;
  element.remove();
  return boot;
}

export async function readBoot(): Promise<Boot> {
  return takeFromPage() ?? (await call<Boot>('/api/boot'));
}
