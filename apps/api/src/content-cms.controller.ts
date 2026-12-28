import { Body, Controller, Delete, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { ContentCmsPublisher } from './content-cms-sync.js';
import { ContentCmsService } from './content-cms.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ContentCmsConnectionDto, ContentCmsConnectionUpdateDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentCmsController {
  constructor(@Inject(ContentCmsService) private readonly cms: ContentCmsService,
    @Inject(ContentCmsPublisher) private readonly publisher: ContentCmsPublisher) {}

  @Get('cms-connections')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.cms.list(tenant, id);
  }

  @AccountRequired('connect a provider')
  @DemoUnavailable(demoMessages.publishing)
  @Post('cms-connections')
  create(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ContentCmsConnectionDto)) input: ContentCmsConnectionDto) {
    return this.cms.create(tenant, id, input);
  }

  @AccountRequired('connect a provider')
  @DemoUnavailable(demoMessages.publishing)
  @Patch('cms-connections/:connectionId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('connectionId', ParseUUIDPipe) connectionId: string,
    @Body(validate(ContentCmsConnectionUpdateDto)) input: ContentCmsConnectionUpdateDto) {
    return this.cms.update(tenant, id, connectionId, input);
  }

  @Delete('cms-connections/:connectionId')
  remove(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('connectionId', ParseUUIDPipe) connectionId: string) {
    return this.cms.remove(tenant, id, connectionId);
  }

  @AccountRequired('connect a provider')
  @DemoUnavailable(demoMessages.publishing)
  @Post('cms-connections/:connectionId/check') @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('connectionId', ParseUUIDPipe) connectionId: string) {
    return this.cms.check(tenant, id, connectionId);
  }

  @Get('cms-connections/:connectionId/syncs')
  syncs(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('connectionId', ParseUUIDPipe) connectionId: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.cms.syncs(tenant, id, connectionId, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.publishing)
  @Post('cms-syncs/:syncId/retry') @HttpCode(200)
  async retry(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('syncId', ParseUUIDPipe) syncId: string) {
    const sync = await this.cms.retry(tenant, id, syncId);
    void this.publisher.wake();
    return sync;
  }
}
