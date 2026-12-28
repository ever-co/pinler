import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentIndexChecksService, ContentIndexInspector } from './content-index-checks.service.js';
import { ContentIndexer, ContentIndexingService } from './content-indexing.service.js';
import { ContentSiteService } from './content-site.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ContentSiteDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentSiteController {
  constructor(@Inject(ContentSiteService) private readonly sites: ContentSiteService,
    @Inject(ContentIndexingService) private readonly indexing: ContentIndexingService,
    @Inject(ContentIndexer) private readonly indexer: ContentIndexer,
    @Inject(ContentIndexChecksService) private readonly checks: ContentIndexChecksService,
    @Inject(ContentIndexInspector) private readonly inspector: ContentIndexInspector) {}

  @Get('site')
  site(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.sites.site(tenant, id);
  }

  @DemoUnavailable(demoMessages.publishing)
  @Patch('site')
  save(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ContentSiteDto)) input: ContentSiteDto) {
    return this.sites.save(tenant, id, input);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('site/key-check') @HttpCode(200)
  checkKey(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.sites.checkKey(tenant, id);
  }

  @Get('index-pings')
  pings(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.indexing.pings(tenant, id, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.publishing)
  @Post('index-pings/:pingId/retry') @HttpCode(200)
  async retry(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pingId', ParseUUIDPipe) pingId: string) {
    const ping = await this.indexing.retry(tenant, id, pingId);
    void this.indexer.wake();
    return ping;
  }

  @Get('index-checks')
  indexChecks(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.checks.checks(tenant, id, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('articles/:articleId/index-check') @HttpCode(200)
  async checkIndex(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string) {
    const check = await this.checks.checkNow(tenant, id, articleId);
    void this.inspector.wake();
    return check;
  }
}
