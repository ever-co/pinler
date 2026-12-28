import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentLinkPagesService } from './content-link-pages.service.js';
import { ContentUpdatesService } from './content-updates.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { LinkPageDto, LinkPageUpdateDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentLinksController {
  constructor(@Inject(ContentLinkPagesService) private readonly pages: ContentLinkPagesService,
    @Inject(ContentUpdatesService) private readonly upkeep: ContentUpdatesService) {}

  @Get('link-pages')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.pages.list(tenant, id, pageFrom(limit, offset));
  }

  @Post('link-pages')
  add(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(LinkPageDto)) input: LinkPageDto) {
    return this.pages.add(tenant, id, input);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('link-pages/refresh') @HttpCode(200)
  refresh(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.pages.refresh(tenant, id);
  }

  @Get('link-refreshes')
  refreshes(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.pages.refreshes(tenant, id, pageFrom(limit, offset));
  }

  @Patch('link-pages/:pageId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('pageId', ParseUUIDPipe) pageId: string, @Body(validate(LinkPageUpdateDto)) input: LinkPageUpdateDto) {
    return this.pages.update(tenant, id, pageId, input);
  }

  @Get('articles/:articleId/link-suggestions')
  suggestions(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string) {
    return this.pages.suggestions(tenant, id, articleId);
  }

  @Get('updates')
  updates(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.upkeep.updates(tenant, id);
  }
}
