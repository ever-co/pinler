import { Controller, Delete, Get, Header, HttpCode, Inject, Param, ParseUUIDPipe, Post, Query, UseGuards } from '@nestjs/common';
import { AccountRequired, Tenant, TenantGuard } from './access.js';
import { ListingBadges } from './listing-badges.js';
import { pageFrom } from './research.service.js';

@Controller('v1/projects/:id/submissions/badge')
@UseGuards(TenantGuard)
export class ListingBadgeController {
  constructor(@Inject(ListingBadges) private readonly badges: ListingBadges) {}

  @Get()
  status(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.badges.status(tenant, id);
  }

  @AccountRequired('publish a listing badge')
  @Post() @HttpCode(201)
  enable(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.badges.enable(tenant, id);
  }

  @Delete()
  disable(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.badges.disable(tenant, id);
  }
}

// Public on purpose: the badge sits in a README, and its link leads to the evidence.
@Controller('v1/shared/listing-badges/:badgeId')
export class SharedListingBadgeController {
  constructor(@Inject(ListingBadges) private readonly badges: ListingBadges) {}

  @Get() @Header('Cache-Control', 'no-store')
  evidence(@Param('badgeId') badgeId: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.badges.evidence(badgeId, pageFrom(limit, offset));
  }

  @Get('badge.svg')
  @Header('Content-Type', 'image/svg+xml; charset=utf-8')
  @Header('Cache-Control', 'public, max-age=3600')
  @Header('Content-Security-Policy', "default-src 'none'; style-src 'unsafe-inline'")
  image(@Param('badgeId') badgeId: string) {
    return this.badges.image(badgeId);
  }
}
