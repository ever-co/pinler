// SPDX-License-Identifier: Apache-2.0
// Loaded into the old API with --import. It changes nothing the old code does: it writes down the error that ends the
// process, and when the recorder asks over the IPC line, it reads the two rule registries of the old rules file,
// which that file keeps to itself.
import { writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';

const { RECORD_ERROR_FILE: errorFile, RECORD_RULES_URL: rulesUrl } = process.env;

process.on('uncaughtExceptionMonitor', (error, origin) => {
  const seen = { origin, name: error?.name ?? null, code: error?.code ?? null, message: error?.message ?? String(error) };
  writeFileSync(errorFile, JSON.stringify(seen));
});

registerHooks({
  load(url, context, next) {
    const loaded = next(url, context);
    if (url !== rulesUrl) return loaded;
    const extra = '\nexport { pageRules as recordedPageRules, recommendationRules as recordedRecommendationRules };\n';
    return { ...loaded, source: String(loaded.source) + extra };
  },
});

function pageRuleOf(rule) {
  const seen = { id: rule.id };
  if (Object.hasOwn(rule, 'optIn')) seen.optIn = rule.optIn;
  return seen;
}

process.on('message', async (question) => {
  if (question !== 'registries') return;
  const rules = await import(rulesUrl);
  process.send({
    pageRules: [...rules.recordedPageRules.values()].map(pageRuleOf),
    recommendationRules: [...rules.recordedRecommendationRules.values()].map((rule) => rule.id),
  });
});
