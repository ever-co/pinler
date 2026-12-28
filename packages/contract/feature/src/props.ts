// SPDX-License-Identifier: Apache-2.0
import type { Project } from '@ever-pinler/runtime-api-client';
import type { SignIn } from '@ever-pinler/runtime-web-client';

/** What every section of a project is given. */
export interface SectionProps {
  project: Project;
  /** The address of the project, without a slash at the end. */
  base: string;
}

export type PanelPlace = 'closed' | 'left' | 'right' | 'full';

export interface SidePanelProps {
  project: Project;
  place: PanelPlace;
  onPlace: (place: PanelPlace) => void;
  /** Called when a person follows a link inside the panel: it closes and the focus stays with the new page. */
  onFollow: () => void;
  visitor: boolean;
}

export interface SignInProps {
  signIn: SignIn;
  sourceOffer: boolean;
  /** Call it once the session is there. The app then opens the address the person asked for. */
  onSignedIn: () => Promise<void>;
}
