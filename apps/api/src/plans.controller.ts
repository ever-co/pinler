import { Body, Controller, Get, Headers, HttpCode, Inject, Param, ParseIntPipe, ParseUUIDPipe, Patch, Post, Query, UseGuards } from '@nestjs/common';
import { AccountRequired, IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { DashboardService } from './dashboard.service.js';
import { AnswerCohortsService, dateWindow } from './answer-cohorts.service.js';
import { ActionPatchDto, idempotencyKey, RankWatchDto, validate, WatchItemDto, WatchScheduleDto } from './dto.js';
import { RankWatchService } from './rank-watch.service.js';
import { PlansService } from './plans.service.js';
import { pageFrom, ResearchService } from './research.service.js';
import { ResearchWorker } from './worker.service.js';

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class PlansController {
  constructor(@Inject(PlansService) private readonly plans: PlansService,
    @Inject(RankWatchService) private readonly rankWatches: RankWatchService,
    @Inject(DashboardService) private readonly dashboard: DashboardService,
    @Inject(AnswerCohortsService) private readonly cohorts: AnswerCohortsService,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ResearchWorker) private readonly worker: ResearchWorker) {}

  @IntegrationAccess('read')
  @Get('dashboard')
  metrics(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('days') days?: string) {
    return this.dashboard.read(tenant, id, days);
  }

  @IntegrationAccess('read')
  @Get('answer-cohorts')
  answerCohorts(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Query('baselineFrom') baselineFrom?: string, @Query('baselineTo') baselineTo?: string,
    @Query('currentFrom') currentFrom?: string, @Query('currentTo') currentTo?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string,
    @Query('evidenceLimit') evidenceLimit?: string, @Query('evidenceOffset') evidenceOffset?: string) {
    return this.cohorts.read(tenant, id, dateWindow(baselineFrom, baselineTo), dateWindow(currentFrom, currentTo),
      pageFrom(limit, offset), pageFrom(evidenceLimit ?? '5', evidenceOffset));
  }

  @IntegrationAccess('read')
  @Get('runs/:runId/observations/:index/rank-watch')
  rankOptions(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('runId', ParseUUIDPipe) runId: string, @Param('index', ParseIntPipe) index: number) {
    return this.rankWatches.prepare(tenant, id, runId, index);
  }

  @Post('runs/:runId/observations/:index/rank-watch')
  saveRankWatch(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('runId', ParseUUIDPipe) runId: string, @Param('index', ParseIntPipe) index: number,
    @Body(validate(RankWatchDto)) selection: RankWatchDto) {
    return this.rankWatches.save(tenant, id, runId, index, selection);
  }

  @Post('watchlist')
  saveWatch(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(WatchItemDto)) item: WatchItemDto) {
    return this.plans.saveWatch(tenant, id, item);
  }

  @IntegrationAccess('read')
  @Get('watchlist')
  watchlist(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.plans.watches(tenant, id, pageFrom(limit, offset));
  }

  @IntegrationAccess('research')
  @Post('watchlist/:itemId/runs') @HttpCode(202)
  async runWatch(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('itemId', ParseUUIDPipe) itemId: string, @Headers('idempotency-key') key?: string) {
    const item = await this.plans.watch(tenant, id, itemId);
    const result = await this.research.collect(tenant, id, item, idempotencyKey(key));
    this.worker.wake();
    return result;
  }

  @AccountRequired('schedule recurring research')
  @Post('watchlist/:itemId/schedules')
  async scheduleWatch(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('itemId', ParseUUIDPipe) itemId: string, @Body(validate(WatchScheduleDto)) settings: WatchScheduleDto) {
    const item = await this.plans.watch(tenant, id, itemId);
    return this.research.schedule(tenant, id, { ...item, intervalMinutes: settings.intervalMinutes });
  }

  @IntegrationAccess('read')
  @Get('actions')
  actions(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.plans.listActions(tenant, id, pageFrom(limit, offset));
  }

  @Patch('actions/:actionId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('actionId', ParseUUIDPipe) actionId: string, @Body(validate(ActionPatchDto)) patch: ActionPatchDto) {
    return this.plans.updateAction(tenant, id, actionId, patch);
  }
}
