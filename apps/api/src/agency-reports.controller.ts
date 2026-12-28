import {
  Body,
  Controller,
  Delete,
  Get,
  Header,
  Headers,
  HttpCode,
  Inject,
  Param,
  ParseUUIDPipe,
  Post,
  Query,
  UseGuards,
} from '@nestjs/common';
import { Transform } from 'class-transformer';
import {
  ArrayMaxSize,
  ArrayMinSize,
  ArrayUnique,
  Equals,
  IsArray,
  IsInt,
  IsOptional,
  IsString,
  IsUUID,
  Length,
  Matches,
  Max,
  Min,
} from 'class-validator';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { validate } from './dto.js';
import { pageFrom } from './research.service.js';
import { AgencyReports } from './agency-reports.service.js';

class ReportInput {
  @IsString()
  @Length(1, 100)
  @Transform(({ value }) => (typeof value === 'string' ? value.trim() : value))
  title!: string;
}
class InviteInput {
  @IsString() @Matches(/^pinv_[A-Za-z0-9_-]{43}$/) token!: string;
}
class ApprovalInput extends InviteInput {
  @IsUUID() reportId!: string;
  @Equals('answer-citation-evidence') dataset!: 'answer-citation-evidence';
  @IsString()
  @Length(1, 80)
  @Transform(({ value }) => (typeof value === 'string' ? value.trim() : value))
  label!: string;
}
class ShareInput {
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(20) @ArrayUnique() @IsUUID('4', { each: true }) approvalIds!: string[];
  @IsOptional() @IsInt() @Min(1) @Max(720) hours?: number;
}
const privateResponse = () => Header('Cache-Control', 'private, no-store');
const project = () => Param('id', ParseUUIDPipe);
const report = () => Param('reportId', ParseUUIDPipe);

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class AgencyReportsController {
  constructor(@Inject(AgencyReports) private readonly service: AgencyReports) {}
  @Get('agency-reports')
  @privateResponse()
  list(
    @Tenant() tenant: string,
    @project() id: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    return this.service.list(tenant, id, pageFrom(limit, offset));
  }
  @AccountRequired('share agency reports')
  @Post('agency-reports')
  @privateResponse()
  create(@Tenant() tenant: string, @project() id: string, @Body(validate(ReportInput)) input: ReportInput) {
    return this.service.create(tenant, id, input.title);
  }
  @AccountRequired('share agency reports')
  @Post('agency-reports/:reportId/invitation')
  @privateResponse()
  invite(@Tenant() tenant: string, @project() id: string, @report() reportId: string) {
    return this.service.invite(tenant, id, reportId);
  }
  @AccountRequired('share agency reports')
  @Delete('agency-reports/:reportId/invitation')
  @privateResponse()
  stopInvites(@Tenant() tenant: string, @project() id: string, @report() reportId: string) {
    return this.service.revokeLink(tenant, id, reportId, 'invite');
  }
  @Get('agency-reports/:reportId/sources')
  @privateResponse()
  sources(
    @Tenant() tenant: string,
    @project() id: string,
    @report() reportId: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    return this.service.sources(tenant, id, reportId, pageFrom(limit, offset));
  }
  @AccountRequired('share agency reports')
  @Post('agency-reports/:reportId/share')
  @privateResponse()
  issue(
    @Tenant() tenant: string,
    @project() id: string,
    @report() reportId: string,
    @Body(validate(ShareInput)) input: ShareInput,
  ) {
    return this.service.issueShare(tenant, id, reportId, input.approvalIds, input.hours ?? 168);
  }
  @AccountRequired('share agency reports')
  @Delete('agency-reports/:reportId/share')
  @privateResponse()
  revoke(@Tenant() tenant: string, @project() id: string, @report() reportId: string) {
    return this.service.revokeLink(tenant, id, reportId, 'share');
  }
  @Get('agency-reports/:reportId/summary')
  @privateResponse()
  summary(
    @Tenant() tenant: string,
    @project() id: string,
    @report() reportId: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    return this.service.ownerSummary(tenant, id, reportId, pageFrom(limit, offset));
  }
  @AccountRequired('share agency reports')
  @Post('agency-invitations/preview')
  @HttpCode(200)
  @privateResponse()
  preview(@Tenant() tenant: string, @project() id: string, @Body(validate(InviteInput)) input: InviteInput) {
    return this.service.preview(tenant, id, input.token);
  }
  @AccountRequired('share agency reports')
  @Post('agency-approvals')
  @privateResponse()
  approve(@Tenant() tenant: string, @project() id: string, @Body(validate(ApprovalInput)) input: ApprovalInput) {
    return this.service.approve(tenant, id, input.reportId, input.token, input.label);
  }
  @Get('agency-approvals')
  @privateResponse()
  approvals(
    @Tenant() tenant: string,
    @project() id: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    return this.service.approvals(tenant, id, pageFrom(limit, offset));
  }
  @AccountRequired('share agency reports')
  @Delete('agency-approvals/:approvalId')
  @privateResponse()
  withdraw(
    @Tenant() tenant: string,
    @project() id: string,
    @Param('approvalId', ParseUUIDPipe) approvalId: string,
  ) {
    return this.service.withdraw(tenant, id, approvalId);
  }
}

@Controller('v1/shared/agency-reports')
export class SharedAgencyController {
  constructor(@Inject(AgencyReports) private readonly service: AgencyReports) {}
  @Get(':reportId')
  @privateResponse()
  view(
    @report() reportId: string,
    @Headers('authorization') authorization?: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string,
  ) {
    return this.service.sharedSummary(reportId, authorization, pageFrom(limit, offset));
  }
}
