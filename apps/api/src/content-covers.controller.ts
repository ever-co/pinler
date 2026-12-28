import { Body, Controller, Delete, Get, Inject, Param, ParseIntPipe, ParseUUIDPipe, Put, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentCoversService } from './content-covers.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ArticleCoverDto, validate } from './dto.js';

@Controller('v1/projects/:id/content/articles/:articleId')
@UseGuards(TenantGuard)
export class ContentCoversController {
  constructor(@Inject(ContentCoversService) private readonly covers: ContentCoversService) {}

  @DemoUnavailable(demoMessages.outside)
  @Get('cover-options')
  options(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Query('q') words?: string) {
    return this.covers.options(tenant, id, articleId, words);
  }

  @DemoUnavailable(demoMessages.outside)
  @Put('cover')
  set(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(ArticleCoverDto)) input: ArticleCoverDto) {
    return this.covers.set(tenant, id, articleId, input);
  }

  @Delete('cover')
  remove(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Query('revision', ParseIntPipe) revision: number) {
    return this.covers.remove(tenant, id, articleId, revision);
  }
}
