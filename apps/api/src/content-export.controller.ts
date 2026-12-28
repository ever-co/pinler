import { Controller, Get, Inject, Param, ParseUUIDPipe, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentExportService } from './content-export.service.js';

@Controller('v1/projects/:id/content/export')
@UseGuards(TenantGuard)
export class ContentExportController {
  constructor(@Inject(ContentExportService) private readonly exports: ContentExportService) {}

  @Get()
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.exports.export(tenant, id);
  }
}
