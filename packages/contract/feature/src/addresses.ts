// SPDX-License-Identifier: Apache-2.0
// The addresses the frame answers itself. No feature can take them.

/**
 * What a changing part of an address may be. An address with anything else in it opens nothing. The server reads this
 * pattern as well, so it names each letter: `\w` means more of them there.
 */
export const changingPart = '[A-Za-z0-9_-]+';

/** The start, and a project without a section. Both show the home section, or the frame alone without it. */
export const startPaths = ['/', '/projects/:project'] as const;

/** Settings, and below it one address for each settings section a feature brings. */
export const settingsPath = '/settings';

/** The preferences of the person in this browser: the theme, where the App Launcher stands. */
export const preferencesPath = '/preferences';

/** The form of a new project. Every address below it shows the form as well. */
export const newProjectPath = '/projects/new';

/** First parts of an address that the server answers itself and never hands to the app. */
export const serverParts: readonly string[] = ['api', 'assets', 'launch'];
