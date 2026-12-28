// SPDX-License-Identifier: Apache-2.0
// These three sentences came from the server in front of the old API. People know them and tests read them.
export default {
  noAnswer: 'Unable to reach the research API.',
  notReadable: 'The research API returned an unexpected response.',
  refused: 'This request could not be completed.',
} as const;
