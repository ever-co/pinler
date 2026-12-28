import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Post, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentWriter, ContentWritingService } from './content-writing.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { validate, WriteArticleDto } from './dto.js';

@Controller('v1')
@UseGuards(TenantGuard)
export class ContentWritingController {
  constructor(@Inject(ContentWritingService) private readonly writing: ContentWritingService,
    @Inject(ContentWriter) private readonly worker: ContentWriter) {}

  @Get('writers')
  writers(@Tenant() tenant: string) {
    return this.writing.writers(tenant);
  }

  @DemoUnavailable(demoMessages.writing)
  @Post('projects/:id/content/headlines/:headlineId/write')
  @HttpCode(202)
  async write(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string, @Body(validate(WriteArticleDto)) input: WriteArticleDto) {
    const job = await this.writing.start(tenant, id, headlineId, input.writerId);
    void this.worker.wake();
    return job;
  }

  @Get('projects/:id/content/headlines/:headlineId/writing')
  writingStatus(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('headlineId', ParseUUIDPipe) headlineId: string) {
    return this.writing.status(tenant, id, headlineId);
  }
}
