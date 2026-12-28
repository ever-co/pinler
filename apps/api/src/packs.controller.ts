import { Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Post, UseGuards } from '@nestjs/common';
import { IsInt, Min } from 'class-validator';
import { IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { validate } from './dto.js';
import { PacksService } from './packs.service.js';

class ApplyPackDto {
  @IsInt() @Min(1) revision!: number;
}

@Controller('v1/projects/:id/packs')
@UseGuards(TenantGuard)
export class PacksController {
  constructor(@Inject(PacksService) private readonly packs: PacksService) {}
  @IntegrationAccess('read')
  @Get()
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) { return this.packs.list(tenant, id); }

  @IntegrationAccess('read')
  @Get(':packId')
  preview(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('packId') packId: string) {
    return this.packs.read(tenant, id, packId);
  }

  @Post(':packId/apply') @HttpCode(200)
  apply(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('packId') packId: string,
    @Body(validate(ApplyPackDto)) body: ApplyPackDto) {
    return this.packs.read(tenant, id, packId, body.revision);
  }
}
