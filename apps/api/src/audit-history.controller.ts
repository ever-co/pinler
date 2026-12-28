import { BadRequestException, Controller, Get, Inject, Param, ParseUUIDPipe, Query, UseGuards } from '@nestjs/common';
import { IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { pageFrom } from './research.service.js';
import { AuditHistoryService } from './audit-history.service.js';
import { AuditCampaignService } from './audit-campaign.service.js';

function reportPage(limit?: string, offset?: string) {
  const page = pageFrom(limit ?? '10', offset);
  if (page.limit > 50) throw new BadRequestException('Audit history pages allow up to 50 entries.');
  return page;
}

@Controller('v1/projects/:id/audit-campaign')
@UseGuards(TenantGuard)
export class AuditCampaignController {
  constructor(@Inject(AuditCampaignService) private readonly campaigns: AuditCampaignService) {}
  @IntegrationAccess('read')
  @Get()
  report(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Query('anchorRunId', ParseUUIDPipe) anchorRunId: string,
    @Query('from') from?: string, @Query('to') to?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string,
  ) {
    return this.campaigns.report(tenant, id, anchorRunId, from, to, reportPage(limit, offset));
  }
}
@Controller('v1/projects/:id/audit-history')
@UseGuards(TenantGuard)
export class AuditHistoryController {
  constructor(@Inject(AuditHistoryService) private readonly audits: AuditHistoryService) {}
  @IntegrationAccess('read')
  @Get()
  history(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Query('from') from?: string,
    @Query('to') to?: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string
  ) {
    return this.audits.history(tenant, id, from, to, reportPage(limit, offset));
  }
  @IntegrationAccess('read')
  @Get(':baselineId/compare/:currentId')
  comparison(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('baselineId', ParseUUIDPipe) baselineId: string,
    @Param('currentId', ParseUUIDPipe) currentId: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string
  ) {
    return this.audits.comparison(tenant, id, baselineId, currentId, reportPage(limit, offset));
  }
}
