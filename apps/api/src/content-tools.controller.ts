import { Body, Controller, Delete, HttpCode, Inject, Param, ParseIntPipe, ParseUUIDPipe, Post, Put, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentArticlesService } from './content-articles.service.js';
import { ContentToolWriter, ContentToolWritingService } from './content-tool-writing.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ArticleToolDto, validate, WriteArticleToolDto } from './dto.js';
import { toolHeightRange } from './tool-checks.js';

@Controller('v1/projects/:id/content/articles/:articleId')
@UseGuards(TenantGuard)
export class ContentToolsController {
  constructor(@Inject(ContentArticlesService) private readonly articles: ContentArticlesService,
    @Inject(ContentToolWritingService) private readonly writing: ContentToolWritingService,
    @Inject(ContentToolWriter) private readonly worker: ContentToolWriter) {}

  @Put('tool')
  set(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(ArticleToolDto)) input: ArticleToolDto) {
    const tool = { title: input.title, html: input.html, height: input.height ?? toolHeightRange.fallback };
    return this.articles.changeTool(tenant, id, articleId, input.revision, tool, input.origin ?? 'manual');
  }

  @Delete('tool')
  remove(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Query('revision', ParseIntPipe) revision: number) {
    return this.articles.changeTool(tenant, id, articleId, revision, null, 'manual');
  }

  @DemoUnavailable(demoMessages.writing)
  @Post('tool/write')
  @HttpCode(202)
  async write(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(WriteArticleToolDto)) input: WriteArticleToolDto) {
    const job = await this.writing.start(tenant, id, articleId, input);
    void this.worker.wake();
    return job;
  }
}
