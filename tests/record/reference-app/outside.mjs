// SPDX-License-Identifier: Apache-2.0
// Answers of the outside world that are only known while the example is made, such as a key the app draws itself.
// They are kept in the data folder too, so they still answer after a restart.
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { addresses, answersFolder } from './settings.mjs';

export function outsideAnswers(dataFolder) {
  const exchanges = [];
  return async function answerOutside(added) {
    exchanges.push(...added);
    const about = 'Answers learned while the example workspace was made.';
    await writeFile(join(answersFolder(dataFolder), 'learned.exchanges.json'), JSON.stringify({ about, exchanges }, null, 2) + '\n');
    const response = await fetch(addresses.standIn + '/_standin/exchanges', { method: 'POST', body: JSON.stringify({ exchanges: added }) });
    if (!response.ok) throw new Error('The stand-in refused an answer: ' + (await response.text()));
  };
}

// A request nobody wrote an answer for would leave an accidental state in the example, so it stops the fill.
export async function refuseUnknownRequests() {
  const response = await fetch(addresses.standIn + '/_standin/unknown');
  const unknown = await response.json();
  if (!unknown.length) return;
  throw new Error('No answer is written for: ' + unknown.map(({ method, url }) => method + ' ' + url).join(', '));
}
