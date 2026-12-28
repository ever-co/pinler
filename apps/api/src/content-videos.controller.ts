import { Controller, Get, Inject, Param, ParseUUIDPipe, Query, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentVideosService } from './content-videos.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentVideosController {
  constructor(@Inject(ContentVideosService) private readonly videos: ContentVideosService) {}

  @Get('video-options')
  options(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('run', ParseUUIDPipe) runId: string) {
    return this.videos.options(tenant, id, runId);
  }

  @DemoUnavailable(demoMessages.outside)
  @Get('video-lookup')
  lookup(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('url') address?: string) {
    return this.videos.lookup(tenant, id, address);
  }
}
