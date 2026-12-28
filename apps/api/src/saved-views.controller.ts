import {
  Body,
  Controller,
  Get,
  Headers,
  Inject,
  Param,
  ParseUUIDPipe,
  Patch,
  Post,
  Query,
  UseGuards
} from '@nestjs/common';
import { IntegrationAccess, Tenant, TenantGuard } from './access.js';
import { idempotencyKey, validate } from './dto.js';
import { pageFrom } from './research.service.js';
import { CreateViewDto, UpdateViewDto } from './saved-view-input.js';
import { SavedViewsService } from './saved-views.service.js';
@Controller('v1/projects/:id/saved-views')
@UseGuards(TenantGuard)
export class SavedViewsController {
  constructor(@Inject(SavedViewsService) private readonly views: SavedViewsService) {}
  @IntegrationAccess('read')
  @Get() list(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Query('state') state?: string,
    @Query('limit') limit?: string,
    @Query('offset') offset?: string
  ) {
    return this.views.list(tenant, id, state, pageFrom(limit, offset));
  }
  @Post() create(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(CreateViewDto)) body: CreateViewDto,
    @Headers('idempotency-key') key?: string
  ) {
    return this.views.create(tenant, id, body, idempotencyKey(key));
  }
  @IntegrationAccess('read')
  @Get(':viewId') get(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('viewId', ParseUUIDPipe) viewId: string
  ) {
    return this.views.get(tenant, id, viewId);
  }
  @Patch(':viewId') update(
    @Tenant() tenant: string,
    @Param('id', ParseUUIDPipe) id: string,
    @Param('viewId', ParseUUIDPipe) viewId: string,
    @Body(validate(UpdateViewDto)) body: UpdateViewDto
  ) {
    return this.views.update(tenant, id, viewId, body);
  }
}
