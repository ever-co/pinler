import { Body, Controller, Get, Inject, Param, ParseUUIDPipe, Post, Query, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentSourcesService } from './content-sources.service.js';
import { SourcedHeadlineDto, validate } from './dto.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentSourcesController {
  constructor(@Inject(ContentSourcesService) private readonly sources: ContentSourcesService) {}

  @Get('news-options')
  options(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('run', ParseUUIDPipe) runId: string) {
    return this.sources.options(tenant, id, runId);
  }

  @Get('transcript-options')
  transcriptOption(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Query('run', ParseUUIDPipe) runId: string) {
    return this.sources.transcriptOption(tenant, id, runId);
  }

  @Post('sourced-headlines')
  plan(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(SourcedHeadlineDto)) input: SourcedHeadlineDto) {
    return this.sources.planStory(tenant, id, input);
  }
}
