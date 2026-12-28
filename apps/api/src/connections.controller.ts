import { Body, Controller, Delete, Get, HttpCode, Inject, Param, Patch, Post, UseGuards } from '@nestjs/common';
import { AccountRequired, OwnersOnly, Tenant, TenantGuard } from './access.js';
import { ConnectionsService } from './connections.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { OAuthCompleteDto, ProviderPatchDto, validate } from './dto.js';
import { GoogleOAuthService } from './google-oauth.service.js';

@Controller('v1/providers/:providerId')
@UseGuards(TenantGuard)
export class ConnectionsController {
  constructor(@Inject(ConnectionsService) private readonly settings: ConnectionsService,
    @Inject(GoogleOAuthService) private readonly google: GoogleOAuthService) {}
  @Get('settings')
  read(@Tenant() tenant: string, @Param('providerId') id: string) { return this.settings.view(tenant, id); }
  @DemoUnavailable(demoMessages.accounts)
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @Patch('settings')
  change(@Tenant() tenant: string, @Param('providerId') id: string, @Body(validate(ProviderPatchDto)) input: ProviderPatchDto) {
    return this.settings.patch(tenant, id, input);
  }
  @DemoUnavailable(demoMessages.accounts)
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @Delete('settings')
  disconnect(@Tenant() tenant: string, @Param('providerId') id: string) { return this.settings.disconnect(tenant, id); }

  @DemoUnavailable(demoMessages.accounts)
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @Post('oauth/start') @HttpCode(200)
  authorize(@Tenant() tenant: string, @Param('providerId') id: string) { return this.google.start(tenant, id); }
  @DemoUnavailable(demoMessages.accounts)
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @Post('oauth/complete') @HttpCode(200)
  complete(@Tenant() tenant: string, @Param('providerId') id: string, @Body(validate(OAuthCompleteDto)) input: OAuthCompleteDto) {
    return this.google.complete(tenant, id, input);
  }
  @DemoUnavailable(demoMessages.accounts)
  @Get('properties')
  properties(@Tenant() tenant: string, @Param('providerId') id: string) { return this.google.properties(tenant, id); }
}
