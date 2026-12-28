import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Put, Query, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentPlanService } from './content-plan.service.js';
import { AddContentHeadlinesDto, ContentHeadlineUpdateDto, ContentSettingsDto, SuggestContentHeadlinesDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentController {
  constructor(@Inject(ContentPlanService) private readonly plan: ContentPlanService) {}

  @Get('settings')
  settings(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.plan.settings(tenant, id);
  }

  @Put('settings')
  saveSettings(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ContentSettingsDto)) input: ContentSettingsDto) {
    return this.plan.saveSettings(tenant, id, input);
  }

  @Post('headlines') @HttpCode(200)
  add(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(AddContentHeadlinesDto)) input: AddContentHeadlinesDto) {
    return this.plan.add(tenant, id, input);
  }

  @Post('suggestions') @HttpCode(200)
  suggest(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(SuggestContentHeadlinesDto)) input: SuggestContentHeadlinesDto) {
    return this.plan.suggest(tenant, id, input);
  }

  @Get('headlines')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.plan.list(tenant, id, pageFrom(limit, offset), state);
  }

  @Get('queue')
  queue(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.plan.queue(tenant, id, pageFrom(limit, offset));
  }

  @Get('headlines/:headlineId')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string) {
    return this.plan.read(tenant, id, headlineId);
  }

  @Patch('headlines/:headlineId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string,
    @Body(validate(ContentHeadlineUpdateDto)) input: ContentHeadlineUpdateDto) {
    return this.plan.update(tenant, id, headlineId, input);
  }

  @Post('headlines/:headlineId/schedule') @HttpCode(200)
  schedule(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string) {
    return this.plan.schedule(tenant, id, headlineId);
  }

  @Post('headlines/:headlineId/decline') @HttpCode(200)
  decline(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string) {
    return this.plan.decline(tenant, id, headlineId);
  }
}
