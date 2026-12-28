import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Post, Query, UseGuards } from '@nestjs/common';
import { IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { ContentPublishingService } from './content-publishing.service.js';
import { ApproveArticleDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentPublishingController {
  constructor(@Inject(ContentPublishingService) private readonly publishing: ContentPublishingService) {}

  @Post('articles/:articleId/publish') @HttpCode(200)
  publish(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(ApproveArticleDto)) input: ApproveArticleDto) {
    return this.publishing.publish(tenant, id, articleId, input);
  }

  @Post('articles/:articleId/unpublish') @HttpCode(200)
  unpublish(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string) {
    return this.publishing.unpublish(tenant, id, articleId);
  }

  @Get('published')
  @IntegrationAccess('read')
  published(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string, @Query('kind') kind?: string) {
    return this.publishing.published(tenant, id, pageFrom(limit, offset), kind);
  }

  @Get('published/:slug')
  @IntegrationAccess('read')
  publishedBySlug(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('slug') slug: string) {
    return this.publishing.publishedBySlug(tenant, id, slug);
  }
}
