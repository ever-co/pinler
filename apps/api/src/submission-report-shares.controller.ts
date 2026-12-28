import { Body, Controller, Delete, Get, Header, Headers, HttpCode, Inject, Param, ParseUUIDPipe, Post, Query, UseGuards } from '@nestjs/common';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { ReportShareDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';
import { SubmissionReportShares } from './submission-report-shares.js';

const defaultShareHours = 168;

@Controller('v1/projects/:id/submissions/report/share')
@UseGuards(TenantGuard)
export class SubmissionReportShareController {
  constructor(@Inject(SubmissionReportShares) private readonly shares: SubmissionReportShares) {}

  @Get()
  status(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.shares.status(tenant, id);
  }

  @AccountRequired('share the results report')
  @Post() @HttpCode(201) @Header('Cache-Control', 'private, no-store')
  share(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(ReportShareDto)) input: ReportShareDto) {
    return this.shares.share(tenant, id, input.hours ?? defaultShareHours);
  }

  @Delete()
  revoke(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.shares.revoke(tenant, id);
  }
}

@Controller('v1/shared/submission-reports')
export class SharedSubmissionReportController {
  constructor(@Inject(SubmissionReportShares) private readonly shares: SubmissionReportShares) {}

  @Get(':projectId') @Header('Cache-Control', 'private, no-store')
  view(@Param('projectId', ParseUUIDPipe) projectId: string, @Headers('authorization') authorization?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.shares.shared(projectId, authorization, pageFrom(limit, offset));
  }
}
