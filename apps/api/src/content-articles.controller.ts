import { Body, Controller, Get, HttpCode, Inject, Param, ParseIntPipe, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentArticlesService } from './content-articles.service.js';
import { ApproveArticleDto, ArticleUpdateDto, SubmitArticleDraftDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentArticlesController {
  constructor(@Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}

  @Get('headlines/:headlineId/brief')
  brief(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string) {
    return this.articles.brief(tenant, id, headlineId);
  }

  @Post('headlines/:headlineId/article')
  submit(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string,
    @Body(validate(SubmitArticleDraftDto)) input: SubmitArticleDraftDto) {
    return this.articles.submit(tenant, id, headlineId, input);
  }

  @Get('articles')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.articles.list(tenant, id, pageFrom(limit, offset), state);
  }

  @Get('articles/:articleId')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string) {
    return this.articles.read(tenant, id, articleId);
  }

  @Patch('articles/:articleId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(ArticleUpdateDto)) input: ArticleUpdateDto) {
    return this.articles.update(tenant, id, articleId, input);
  }

  @Get('articles/:articleId/versions')
  versions(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.articles.versions(tenant, id, articleId, pageFrom(limit, offset));
  }

  @Get('articles/:articleId/versions/:revision')
  version(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Param('revision', ParseIntPipe) revision: number) {
    return this.articles.version(tenant, id, articleId, revision);
  }

  @Post('articles/:articleId/approve') @HttpCode(200)
  approve(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('articleId', ParseUUIDPipe) articleId: string, @Body(validate(ApproveArticleDto)) input: ApproveArticleDto) {
    return this.articles.approve(tenant, id, articleId, input);
  }
}
