import { BadRequestException, Body, Controller, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ApprovePressReleaseDto, CreatePressReleaseDto, UpdatePressReleaseDto, validate } from './dto.js';
import { pressReleaseFormats, pressReleaseStates } from './press-releases.js';
import { PressReleasesService } from './press-releases.service.js';
import { pageFrom } from './research.service.js';

function releaseState(value?: string) {
  if (value === undefined) return null;
  const state = pressReleaseStates.find(item => item === value);
  if (!state) throw new BadRequestException('Give state as draft, approved or archived.');
  return state;
}

function exportFormat(value?: string) {
  if (value === undefined) return 'markdown';
  const format = pressReleaseFormats.find(item => item === value);
  if (!format) throw new BadRequestException('Give format as markdown, html or text.');
  return format;
}

@Controller('v1/projects/:id/press-releases')
@UseGuards(TenantGuard)
export class PressReleasesController {
  constructor(@Inject(PressReleasesService) private readonly releases: PressReleasesService) {}

  @Get()
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.releases.list(tenant, id, releaseState(state), pageFrom(limit, offset));
  }

  @Post()
  create(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(CreatePressReleaseDto)) input: CreatePressReleaseDto) {
    return this.releases.create(tenant, id, input);
  }

  @Get(':releaseId')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string) {
    return this.releases.read(tenant, id, releaseId);
  }

  @Patch(':releaseId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string, @Body(validate(UpdatePressReleaseDto)) input: UpdatePressReleaseDto) {
    return this.releases.update(tenant, id, releaseId, input);
  }

  @Post(':releaseId/approve') @HttpCode(200)
  approve(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string, @Body(validate(ApprovePressReleaseDto)) input: ApprovePressReleaseDto) {
    return this.releases.approve(tenant, id, releaseId, input);
  }

  @Post(':releaseId/archive') @HttpCode(200)
  archive(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string) {
    return this.releases.archive(tenant, id, releaseId);
  }

  @Post(':releaseId/restore') @HttpCode(200)
  restore(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string) {
    return this.releases.restore(tenant, id, releaseId);
  }

  @Get(':releaseId/export')
  export(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('releaseId', ParseUUIDPipe) releaseId: string, @Query('format') format?: string) {
    return this.releases.export(tenant, id, releaseId, exportFormat(format));
  }
}
