import { BadRequestException, Inject, Injectable, ServiceUnavailableException } from '@nestjs/common';
import { describeProvider, listProviders, planMetering, runProvider, type ProjectScope } from '@ever-pinler/providers';
import { ConnectionsService, type ConnectionReader } from './connections.service.js';
import { analyzesSavedEvidence, DemoMode } from './demo.js';
import type { RunDto } from './dto.js';

@Injectable()
export class ProviderGateway {
  constructor(@Inject(ConnectionsService) private readonly connections: ConnectionsService,
    @Inject(DemoMode) private readonly demo: DemoMode) {}
  list(tenantId: string) { return this.connections.list(tenantId); }

  sampleFields(tenantId: string, request: RunDto): string[] {
    return listProviders({ tenantId }).find(provider => provider.id === request.providerId)
      ?.operations[request.capability]?.sampleFields ?? [];
  }

  plan(request: RunDto, { domain, market, language }: ProjectScope) {
    try { return planMetering(request.providerId, request.capability, request.input, { domain, market, language }); }
    catch (error) { throw new BadRequestException(error instanceof Error ? error.message : 'Invalid operation inputs.'); }
  }

  async assertAvailable(tenantId: string, request: RunDto, project: ProjectScope, reader?: ConnectionReader) {
    const manifest = listProviders({ tenantId }).find(entry => entry.id === request.providerId);
    if (!manifest?.capabilities.includes(request.capability)) {
      throw new BadRequestException('The selected provider does not support this capability.');
    }
    if (this.demo.enabled && !analyzesSavedEvidence(request)) {
      this.demo.refuse('The demo runs no live research. Import a captured answer or a saved page, or open your own workspace to collect live results.');
    }
    const row = await this.connections.row(tenantId, request.providerId, reader);
    if (row?.enabled === false) throw new ServiceUnavailableException('This research provider is disabled.');
    const credentials = this.connections.effectiveCredentials(tenantId, row);
    const provider = describeProvider(request.providerId, { tenantId, credentials });
    if (!provider.configured) throw new ServiceUnavailableException('This research provider requires configuration.');
    return { credentials, plan: this.plan(request, project) };
  }

  collect(request: RunDto, project: { domain: string; market: string; language: string; tenant: string },
    credentials?: Record<string, string>) {
    return runProvider(request.providerId, request.capability, request.input, {
      domain: project.domain, market: project.market, language: project.language, tenantId: project.tenant, credentials,
    });
  }
}
