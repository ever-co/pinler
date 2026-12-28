// SPDX-License-Identifier: Apache-2.0
import { compose, type Feature } from '@ever-pinler/contract-feature';
import { alertsFeature } from '@ever-pinler/feature-alerts';
import { auditsFeature } from '@ever-pinler/feature-audits';
import { chatFeature } from '@ever-pinler/feature-chat';
import { connectionsFeature } from '@ever-pinler/feature-connections';
import { contentFeature } from '@ever-pinler/feature-content';
import { homeFeature } from '@ever-pinler/feature-home';
import { identityFeature } from '@ever-pinler/feature-identity';
import { mentionsFeature } from '@ever-pinler/feature-mentions';
import { overviewFeature } from '@ever-pinler/feature-overview';
import { platformFeature } from '@ever-pinler/feature-platform';
import { projectsFeature } from '@ever-pinler/feature-projects';
import { reportsFeature } from '@ever-pinler/feature-reports';
import { researchFeature } from '@ever-pinler/feature-research';
import { siteDataFeature } from '@ever-pinler/feature-site-data';
import { submissionsFeature } from '@ever-pinler/feature-submissions';
import { toolboxFeature } from '@ever-pinler/feature-toolbox';
import { visibilityFeature } from '@ever-pinler/feature-visibility';

/** Every feature of the app. This file is the only place that names features. The build reads it as well. */
export const features: readonly Feature[] = [
  alertsFeature,
  auditsFeature,
  chatFeature,
  connectionsFeature,
  contentFeature,
  homeFeature,
  identityFeature,
  mentionsFeature,
  overviewFeature,
  platformFeature,
  projectsFeature,
  reportsFeature,
  researchFeature,
  siteDataFeature,
  submissionsFeature,
  toolboxFeature,
  visibilityFeature,
];

async function readGallery(): Promise<Feature> {
  const { galleryFeature } = await import('./gallery/index.ts');
  return galleryFeature;
}

function fitsBeside(release: readonly Feature[], standIn: Feature) {
  try {
    compose([...release, standIn]);
    return true;
  } catch {
    return false;
  }
}

/**
 * The stand-ins whose place no feature of the release takes. A stand-in that does not fit beside the release would take
 * a place of it, so the real feature stands there and the test build proves the frame around it.
 */
export function standInsBeside(release: readonly Feature[], standIns: readonly Feature[]): Feature[] {
  return standIns.filter((standIn) => fitsBeside(release, standIn));
}

/** With those that fill the whole frame, for the browser tests. */
export async function readTestFeatures(): Promise<readonly Feature[]> {
  const { fixtureFeatures, standInFeatures } = await import('@ever-pinler/feature-fixture');
  return [...features, ...standInsBeside(features, standInFeatures), ...fixtureFeatures, await readGallery()];
}

/** The features of this build. Test builds and developer runs show the kit as well. */
export async function readFeatures(): Promise<readonly Feature[]> {
  if (import.meta.env.MODE === 'fixture') return readTestFeatures();
  if (import.meta.env.DEV) return [...features, await readGallery()];
  return features;
}
