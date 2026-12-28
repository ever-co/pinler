import {
  BadRequestException,
  Body,
  ConflictException,
  Controller,
  Get,
  HttpCode,
  Inject,
  NotFoundException,
  Param,
  ParseUUIDPipe,
  Post,
  Query,
  UseGuards,
} from '@nestjs/common';
import { IsBoolean, IsIn, Matches } from 'class-validator';
import { and, desc, eq, getTableColumns, inArray, sql } from 'drizzle-orm';
import type { ResearchAlertTrigger } from '@ever-pinler/plugin-sdk';
import { Tenant, TenantGuard } from './access.js';
import { AlertSinks } from './alert-sinks.js';
import { ResearchDatabase } from './database.js';
import { validate } from './dto.js';
import { pageFrom, ResearchService } from './research.service.js';
import { alertRules, researchAlerts, runs } from './schema.js';

class RuleInput {
  @IsIn(['run-failed', 'rank-changed', 'listing-removed', 'outreach-needs-you', 'pitch-drafted', 'mention-live',
    'mention-removed', 'submissions-weekly']) trigger!: ResearchAlertTrigger;
  @Matches(/^[a-z][a-z0-9-]{0,63}$/) sinkId!: string;
}
class RuleState {
  @IsBoolean() enabled!: boolean;
}

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class AlertsController {
  constructor(
    @Inject(ResearchDatabase) private readonly store: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(AlertSinks) private readonly sinks: AlertSinks,
  ) {}

  @Get('alert-sinks')
  async sinkList(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    await this.research.project(tenant, id);
    return this.sinks.list(tenant);
  }
  @Get('alert-rules')
  async rules(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    await this.research.project(tenant, id);
    return this.store.db
      .select()
      .from(alertRules)
      .where(eq(alertRules.projectId, id))
      .orderBy(desc(alertRules.createdAt), desc(alertRules.id));
  }
  @Post('alert-rules')
  @HttpCode(200)
  async create(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(RuleInput)) input: RuleInput,
  ) {
    await this.research.project(tenant, id);
    if (!this.sinks.allowed(tenant, input.sinkId))
      throw new BadRequestException('This alert sink is unavailable.');
    const [rule] = await this.store.db
      .insert(alertRules)
      .values({ projectId: id, trigger: input.trigger, sinkId: input.sinkId })
      .onConflictDoNothing()
      .returning();
    if (rule) return rule;
    const [existing] = await this.store.db
      .select()
      .from(alertRules)
      .where(
        and(
          eq(alertRules.projectId, id),
          eq(alertRules.trigger, input.trigger),
          eq(alertRules.sinkId, input.sinkId),
        ),
      );
    return existing;
  }
  @Post('alert-rules/:ruleId/state')
  @HttpCode(200)
  async toggle(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('ruleId', ParseUUIDPipe) ruleId: string,
    @Body(validate(RuleState)) input: RuleState,
  ) {
    await this.research.project(tenant, id);
    const where = and(eq(alertRules.projectId, id), eq(alertRules.id, ruleId));
    const [rule] = await this.store.db.select().from(alertRules).where(where);
    if (!rule) throw new NotFoundException('Alert rule was not found.');
    if (input.enabled && !this.sinks.allowed(tenant, rule.sinkId))
      throw new BadRequestException('This alert sink is unavailable.');
    const [updated] = await this.store.db
      .update(alertRules)
      .set({ enabled: input.enabled })
      .where(where)
      .returning();
    return updated;
  }
  @Get('alerts')
  async inbox(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    await this.research.project(tenant, id);
    const page = pageFrom(limit ?? '25', offset);
    const { lease: _, availableAt: __, ...fields } = getTableColumns(researchAlerts);
    return this.store.db
      .select({ ...fields, providerId: runs.providerId, capability: runs.capability, scheduleId: runs.scheduleId })
      .from(researchAlerts)
      .innerJoin(runs, and(eq(runs.projectId, researchAlerts.projectId), eq(runs.id, researchAlerts.runId)))
      .where(eq(researchAlerts.projectId, id))
      .orderBy(desc(researchAlerts.createdAt), desc(researchAlerts.id))
      .limit(page.limit)
      .offset(page.offset);
  }
  @Post('alerts/:alertId/read')
  @HttpCode(200)
  async markRead(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('alertId', ParseUUIDPipe) alertId: string,
  ) {
    await this.research.project(tenant, id);
    const [alert] = await this.store.db
      .update(researchAlerts)
      .set({ readAt: sql`coalesce(${researchAlerts.readAt},now())` })
      .where(and(eq(researchAlerts.projectId, id), eq(researchAlerts.id, alertId)))
      .returning({ id: researchAlerts.id, readAt: researchAlerts.readAt });
    if (!alert) throw new NotFoundException('Alert was not found.');
    return alert;
  }
  @Post('alerts/:alertId/retry')
  @HttpCode(200)
  async retry(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('alertId', ParseUUIDPipe) alertId: string,
  ) {
    await this.research.project(tenant, id);
    const where = and(eq(researchAlerts.projectId, id), eq(researchAlerts.id, alertId));
    const [row] = await this.store.db
      .select({ alert: researchAlerts, enabled: alertRules.enabled })
      .from(researchAlerts)
      .innerJoin(alertRules, eq(researchAlerts.ruleId, alertRules.id))
      .where(where);
    if (!row) throw new NotFoundException('Alert was not found.');
    if (!row.enabled || !this.sinks.get(tenant, row.alert.sinkId))
      throw new ConflictException('Enable the rule and its granted external sink before retrying delivery.');
    if (row.alert.delivery === 'failed' || row.alert.delivery === 'suppressed')
      await this.store.db
        .update(researchAlerts)
        .set({ attempts: 0, delivery: 'queued', availableAt: new Date(), lease: null })
        .where(and(where, inArray(researchAlerts.delivery, ['failed', 'suppressed'])));
    return { id: alertId };
  }
}
