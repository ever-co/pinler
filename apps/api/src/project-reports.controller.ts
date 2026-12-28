import { Controller, Get, Header, Inject, Param, ParseUUIDPipe, Query, UseGuards } from '@nestjs/common';
import { IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { pageFrom } from './research.service.js';
import { ProjectReports } from './project-reports.service.js';

@Controller('v1/projects/:id/reports')
@UseGuards(TenantGuard)
export class ProjectReportsController {
  constructor(@Inject(ProjectReports) private readonly reports: ProjectReports) {}

  @IntegrationAccess('read')
  @Get()
  @Header('Cache-Control', 'private, no-store')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.reports.list(tenant, id, pageFrom(limit, offset));
  }
  @IntegrationAccess('read')
  @Get(':reportId')
  @Header('Cache-Control', 'private, no-store')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('reportId') reportId: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string, @Query('evidenceLimit') evidenceLimit?: string,
    @Query('evidenceOffset') evidenceOffset?: string, @Query('group') group?: string) {
    return this.reports.read(tenant, id, reportId, pageFrom(limit, offset), pageFrom(evidenceLimit ?? '3', evidenceOffset), group);
  }
}
