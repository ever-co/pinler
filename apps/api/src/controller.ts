import {
  Body, Controller, Get, Header, Headers, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query, Res, UseGuards,
} from '@nestjs/common';
import type { Response } from 'express';
import { AccountRequired, CallerIntegrationScope, IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { chatWorkspaceRef } from './account-tenant.js';
import type { IntegrationKeyScope } from './integration-keys.js';
import { BriefDto, idempotencyKey, ProjectDto, RunDto, ScheduleDto, ToggleScheduleDto, validate } from './dto.js';
import { ProviderGateway } from './provider-gateway.js';
import { pageFrom, ResearchService } from './research.service.js';
import { ResearchWorker } from './worker.service.js';
import { UsageService } from './usage.service.js';

@Controller('v1')
@UseGuards(TenantGuard)
export class ResearchController {
  constructor(@Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway,
    @Inject(ResearchWorker) private readonly worker: ResearchWorker,
    @Inject(UsageService) private readonly usage: UsageService) {}

  @Get('usage')
  usageSummary(@Tenant() tenant: string) { return this.usage.read(tenant); }

  @IntegrationAccess('read')
  @Get('providers')
  @Header('Cache-Control', 'private, no-store')
  providersList(@Tenant() tenant: string, @CallerIntegrationScope() scope: IntegrationKeyScope | undefined,
    @Res({ passthrough: true }) response: Response) {
    if (scope) response.setHeader('X-Pinler-Integration-Scope', scope);
    return this.providers.list(tenant);
  }

  @Post('projects')
  create(@Tenant() tenant: string, @Body(validate(ProjectDto)) input: ProjectDto) {
    return this.research.create(tenant, input);
  }

  @IntegrationAccess('read')
  @Get('projects')
  list(@Tenant() tenant: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.research.list(tenant, pageFrom(limit, offset));
  }

  @IntegrationAccess('read')
  @Get('projects/:id')
  @Header('Cache-Control', 'private, no-store')
  async project(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Headers('authorization') authorization: string) {
    const { tenant: _, ...project } = await this.research.project(tenant, id);
    return authorization.startsWith('PinlerSession ') ? { ...project, workspaceRef: chatWorkspaceRef(tenant) } : project;
  }

  @IntegrationAccess('research')
  @Post('projects/:id/runs')
  @HttpCode(202)
  async collect(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(RunDto)) request: RunDto, @Headers('idempotency-key') key?: string) {
    const result = await this.research.collect(tenant, id, request, idempotencyKey(key));
    this.worker.wake();
    return result;
  }

  @IntegrationAccess('read')
  @Get('projects/:id/runs')
  history(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string, @Query('series') series?: string) {
    return this.research.history(tenant, id, pageFrom(limit, offset), series);
  }

  @IntegrationAccess('read')
  @Get('projects/:id/runs/:runId')
  run(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('runId', ParseUUIDPipe) runId: string) {
    return this.research.getRun(tenant, id, runId);
  }

  @IntegrationAccess('read')
  @Get('projects/:id/runs/:runId/compare/:baselineId')
  compare(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('runId', ParseUUIDPipe) runId: string,
    @Param('baselineId', ParseUUIDPipe) baselineId: string) {
    return this.research.compare(tenant, id, runId, baselineId);
  }

  @IntegrationAccess('research')
  @Post('projects/:id/briefs')
  brief(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(BriefDto)) input: BriefDto) {
    return this.research.addBrief(tenant, id, input.runId);
  }

  @IntegrationAccess('research')
  @Post('projects/:id/estimates')
  estimate(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(RunDto)) input: RunDto) {
    return this.research.estimate(tenant, id, input);
  }

  @IntegrationAccess('read')
  @Get('projects/:id/estimates')
  estimates(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.research.listEstimates(tenant, id, pageFrom(limit, offset));
  }

  @IntegrationAccess('read')
  @Get('projects/:id/briefs')
  briefs(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.research.listBriefs(tenant, id, pageFrom(limit, offset));
  }

  @AccountRequired('schedule recurring research')
  @Post('projects/:id/schedules')
  schedule(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ScheduleDto)) request: ScheduleDto) {
    return this.research.schedule(tenant, id, request);
  }

  @Get('projects/:id/schedules')
  schedules(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.research.listSchedules(tenant, id, pageFrom(limit, offset));
  }

  @AccountRequired('schedule recurring research')
  @Patch('projects/:id/schedules/:scheduleId')
  toggle(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('scheduleId', ParseUUIDPipe) scheduleId: string, @Body(validate(ToggleScheduleDto)) input: ToggleScheduleDto) {
    return this.research.toggleSchedule(tenant, id, scheduleId, input.enabled);
  }
}
