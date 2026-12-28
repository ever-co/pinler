import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Put, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { BlockDomainsDto, ImportProspectsDto, OutreachTargetingDto, UpdateProspectDto, validate } from './dto.js';
import { prospectHost, prospectReason, prospectState, ProspectsService } from './prospects.service.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class ProspectsController {
  constructor(@Inject(ProspectsService) private readonly prospects: ProspectsService) {}

  @Get('prospects')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('reason') reason?: string, @Query('host') host?: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    const filters = { state: prospectState(state), reason: prospectReason(reason), host: prospectHost(host) };
    return this.prospects.list(tenant, id, filters, pageFrom(limit, offset));
  }

  @Post('prospects/refresh') @HttpCode(200)
  refresh(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.prospects.refresh(tenant, id);
  }

  @Post('prospects/import') @HttpCode(200)
  import(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ImportProspectsDto)) input: ImportProspectsDto) {
    return this.prospects.import(tenant, id, input);
  }

  @Get('prospects/:prospectId')
  get(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('prospectId', ParseUUIDPipe) prospectId: string) {
    return this.prospects.get(tenant, id, prospectId);
  }

  @Patch('prospects/:prospectId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('prospectId', ParseUUIDPipe) prospectId: string, @Body(validate(UpdateProspectDto)) input: UpdateProspectDto) {
    return this.prospects.update(tenant, id, prospectId, input);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('prospects/:prospectId/check') @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('prospectId', ParseUUIDPipe) prospectId: string) {
    return this.prospects.check(tenant, id, prospectId);
  }

  @Get('outreach/targeting')
  targeting(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.prospects.settings(tenant, id);
  }

  @Put('outreach/targeting')
  saveTargeting(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(OutreachTargetingDto)) input: OutreachTargetingDto) {
    return this.prospects.saveTargeting(tenant, id, input);
  }

  @Get('outreach/blocked-domains')
  blocked(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.prospects.blockedDomains(tenant, id);
  }

  @Post('outreach/blocked-domains') @HttpCode(200)
  block(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(BlockDomainsDto)) input: BlockDomainsDto) {
    return this.prospects.block(tenant, id, input);
  }

  @Post('outreach/blocked-domains/unblock') @HttpCode(200)
  unblock(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(BlockDomainsDto)) input: BlockDomainsDto) {
    return this.prospects.unblock(tenant, id, input);
  }
}
