import { Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Post, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ProjectOwnershipService } from './project-ownership.service.js';

@Controller('v1/projects/:id/ownership')
@UseGuards(TenantGuard)
export class ProjectOwnershipController {
  constructor(@Inject(ProjectOwnershipService) private readonly ownership: ProjectOwnershipService) {}

  @Get()
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.ownership.read(tenant, id);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('check')
  @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.ownership.check(tenant, id);
  }
}
