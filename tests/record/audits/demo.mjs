// SPDX-License-Identifier: Apache-2.0
// The audits of the old demo data: the old seed audits each invented site once per version of its pages, with the real
// page audit over pages it serves itself (`demo-workspaces.service.ts:178-184`). The same calls run here, with the demo's
// own content and its hidden `servedSite`, at the times the seed gives them before the standing moment.
import { firstMoment, idFor, withStandingTimer } from './old-app.mjs';

const dayMs = 86_400_000;

async function demoParts(tools) {
  const content = await tools.old('apps/api/dist/demo-content.js');
  const { demoRoles } = await tools.old('apps/api/dist/demo.js');
  const service = await tools.old('apps/api/dist/demo-workspaces.service.js', ['servedSite']);
  const { auditServedPages } = await tools.old('packages/providers/dist/index.js');
  const { seriesFor } = await tools.old('apps/api/dist/research.service.js');
  const { listProviders } = await tools.old('packages/providers/dist/index.js');
  const tenantOf = (id) => demoRoles.find((role) => role.id === id).tenant;
  const projects = [
    { content: content.marketingProject, tenant: tenantOf('marketing-lead') },
    ...content.agencyClients.map((client) => ({ content: client, tenant: tenantOf('agency-strategist') })),
    { content: content.founderProject, tenant: tenantOf('founder') },
  ];
  // As `ProviderGateway.sampleFields` (`provider-gateway.ts:13-16`).
  const sampleFields = (tenantId, request) => listProviders({ tenantId }).find((provider) => provider.id === request.providerId)
    ?.operations[request.capability]?.sampleFields ?? [];
  return { projects, servedSite: service.servedSite, auditServedPages, seriesFor, sampleFields };
}

// The demo projects with their audits, as the old seed stores them.
export async function demoWorld(tools) {
  const { projects, servedSite, auditServedPages, seriesFor, sampleFields } = await demoParts(tools);
  const now = Date.parse(firstMoment);
  const world = { scope: 'demo', from: 'apps/api/src/demo-workspaces.service.ts', projects: [], runs: [] };
  for (const { content, tenant } of projects) {
    const project = { tenant, domain: content.domain, market: content.market, language: content.language };
    world.projects.push({ name: content.key, id: idFor('demo', content.key), title: content.name, ...project });
    for (const [version, daysAgo] of content.auditDaysAgo.entries()) {
      const input = { url: 'https://' + content.domain + '/', maxPages: 10, discovery: 'links' };
      const request = { providerId: 'page-audit', capability: 'audit', input };
      const context = { domain: content.domain, market: content.market, language: content.language, tenantId: tenant };
      const result = await withStandingTimer(() => auditServedPages(input, context, servedSite(content, version)));
      world.runs.push({ name: content.key + ' audit ' + (version + 1), project: content.key, input,
        series: seriesFor(project, request, sampleFields(tenant, request)), status: 'completed',
        observations: result.observations, recommendations: result.recommendations,
        createdAt: new Date(now - daysAgo * dayMs).toISOString() });
    }
  }
  return world;
}
