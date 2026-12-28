// SPDX-License-Identifier: Apache-2.0
// T1004: stores the agency world, runs the scenario in its order and writes its files.
import { insertProject, insertRun } from '../audits/old-app.mjs';
import { Scenario, agencyWorld } from './agency.mjs';
import { approveSteps, atOnceSteps, createSteps, inviteSteps, limitSteps, oldTestSteps, shareSteps } from './agency-steps.mjs';
import { storeWorld } from './project-world.mjs';

export async function agencyFiles(tools, session) {
  const world = await agencyWorld(tools);
  tools.file('agency-world.json', JSON.stringify(world, null, 1) + '\n');
  await storeWorld(session, world, { insertProject, insertRun });
  const scenario = new Scenario(session, world);
  await oldTestSteps(scenario);
  await createSteps(scenario);
  const invited = await inviteSteps(scenario);
  await approveSteps(scenario, invited);
  await atOnceSteps(scenario);
  const twenty = await limitSteps(scenario);
  await shareSteps(scenario, twenty);
  const privateWords = JSON.stringify(scenario.privateWords);
  tools.file('agency-scenario.json', '{\n"from": ["apps/api/src/agency-reports.controller.ts", "apps/api/src/agency-reports.service.ts", ' +
    '"apps/api/test/agency-reports.test.mjs"],\n"privateWords": ' + privateWords + ',\n"cases": [\n' + scenario.lines.join(',\n') + '\n]\n}\n');
  return { 'agency-scenario': scenario.lines.length };
}
