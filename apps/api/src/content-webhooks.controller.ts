import { Body, Controller, Delete, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Query,
  UseGuards } from '@nestjs/common';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { ContentDeliverer } from './content-delivery.service.js';
import { ContentWebhooksService } from './content-webhooks.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { ContentWebhookDto, ContentWebhookUpdateDto, validate } from './dto.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/content')
@UseGuards(TenantGuard)
export class ContentWebhooksController {
  constructor(@Inject(ContentWebhooksService) private readonly webhooks: ContentWebhooksService,
    @Inject(ContentDeliverer) private readonly deliverer: ContentDeliverer) {}

  @Get('webhooks')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.webhooks.list(tenant, id);
  }

  @AccountRequired('send articles to a webhook')
  @DemoUnavailable(demoMessages.publishing)
  @Post('webhooks')
  create(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ContentWebhookDto)) input: ContentWebhookDto) {
    return this.webhooks.create(tenant, id, input);
  }

  @AccountRequired('send articles to a webhook')
  @DemoUnavailable(demoMessages.publishing)
  @Patch('webhooks/:webhookId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('webhookId', ParseUUIDPipe) webhookId: string,
    @Body(validate(ContentWebhookUpdateDto)) input: ContentWebhookUpdateDto) {
    return this.webhooks.update(tenant, id, webhookId, input);
  }

  @Delete('webhooks/:webhookId')
  remove(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('webhookId', ParseUUIDPipe) webhookId: string) {
    return this.webhooks.remove(tenant, id, webhookId);
  }

  @Get('webhooks/:webhookId/deliveries')
  deliveries(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('webhookId', ParseUUIDPipe) webhookId: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.webhooks.deliveries(tenant, id, webhookId, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.publishing)
  @Post('deliveries/:deliveryId/retry') @HttpCode(200)
  async retry(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('deliveryId', ParseUUIDPipe) deliveryId: string) {
    const delivery = await this.webhooks.retry(tenant, id, deliveryId);
    void this.deliverer.wake();
    return delivery;
  }
}
