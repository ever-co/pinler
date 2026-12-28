import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentRepositoryPublisher } from './content-repository-sync.js';
import { ContentRepositoryService } from './content-repository.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ContentRepositoryDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentRepositoryController {
  constructor(@Inject(ContentRepositoryService) private readonly repositories: ContentRepositoryService,
    @Inject(ContentRepositoryPublisher) private readonly publisher: ContentRepositoryPublisher) {}

  @Get('repository')
  repository(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.repositories.repository(tenant, id);
  }

  @DemoUnavailable(demoMessages.publishing)
  @Patch('repository')
  save(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ContentRepositoryDto)) input: ContentRepositoryDto) {
    return this.repositories.save(tenant, id, input);
  }

  @DemoUnavailable(demoMessages.publishing)
  @Post('repository/check') @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.repositories.check(tenant, id);
  }

  @Get('repository-syncs')
  syncs(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.repositories.syncs(tenant, id, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.publishing)
  @Post('repository-syncs/:syncId/retry') @HttpCode(200)
  async retry(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('syncId', ParseUUIDPipe) syncId: string) {
    const sync = await this.repositories.retry(tenant, id, syncId);
    void this.publisher.wake();
    return sync;
  }
}
