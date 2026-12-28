import { Body, Controller, Delete, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { ContentPageSetsService } from './content-page-sets.service.js';
import { MakePagesDto, PagePreviewDto, PageRowsDto, PageSetDto, PageSetUpdateDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content/page-sets')
@UseGuards(TenantGuard)
export class ContentPageSetsController {
  constructor(@Inject(ContentPageSetsService) private readonly sets: ContentPageSetsService) {}

  @Get()
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.sets.list(tenant, id);
  }

  @Post()
  create(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Body(validate(PageSetDto)) input: PageSetDto) {
    return this.sets.create(tenant, id, input);
  }

  @Get(':setId')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string) {
    return this.sets.read(tenant, id, setId);
  }

  @Patch(':setId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Body(validate(PageSetUpdateDto)) input: PageSetUpdateDto) {
    return this.sets.update(tenant, id, setId, input);
  }

  @Delete(':setId')
  remove(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string) {
    return this.sets.remove(tenant, id, setId);
  }

  @Get(':setId/rows')
  rows(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.sets.rows(tenant, id, setId, pageFrom(limit, offset));
  }

  @Post(':setId/rows')
  addRows(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Body(validate(PageRowsDto)) input: PageRowsDto) {
    return this.sets.addRows(tenant, id, setId, input);
  }

  @Delete(':setId/rows/:rowId')
  removeRow(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Param('rowId', ParseUUIDPipe) rowId: string) {
    return this.sets.removeRow(tenant, id, setId, rowId);
  }

  @Post(':setId/preview') @HttpCode(200)
  preview(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Body(validate(PagePreviewDto)) input: PagePreviewDto) {
    return this.sets.preview(tenant, id, setId, input);
  }

  @Post(':setId/pages') @HttpCode(200)
  make(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Param('setId', ParseUUIDPipe) setId: string,
    @Body(validate(MakePagesDto)) input: MakePagesDto) {
    return this.sets.make(tenant, id, setId, input);
  }
}
