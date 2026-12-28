import { BadRequestException, Body, Controller, Delete, Get, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Put,
  Query, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { FollowUpSettingsDto, OutreachReplyDto, RedirectOutreachThreadDto, UpdateOutreachThreadDto, validate }
  from './dto.js';
import { threadStates } from './outreach.js';
import { OutreachService } from './outreach.service.js';
import { pageFrom } from './research.service.js';

const uuidPattern = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function threadState(value?: string) {
  if (value === undefined) return null;
  const state = threadStates.find(item => item === value);
  if (!state) {
    throw new BadRequestException('Give state as sent, replied, needs-you, agreed, declined, no-answer or redirected.');
  }
  return state;
}

function prospectFilter(value?: string) {
  if (value === undefined) return null;
  if (!uuidPattern.test(value)) throw new BadRequestException('Give prospectId as the id of a prospect.');
  return value;
}

// Registered after the controllers that own outreach/sender, outreach/targeting and outreach/blocked-domains, so
// those fixed paths match before outreach/:threadId does.
@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class OutreachController {
  constructor(@Inject(OutreachService) private readonly outreach: OutreachService) {}

  @Get('outreach/follow-up-settings')
  followUpSettings(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.outreach.followUpSettings(tenant, id);
  }

  @Put('outreach/follow-up-settings')
  saveFollowUpSettings(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(FollowUpSettingsDto)) input: FollowUpSettingsDto) {
    return this.outreach.saveFollowUpSettings(tenant, id, input);
  }

  @Get('outreach/report')
  report(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.outreach.report(tenant, id, pageFrom(limit, offset));
  }

  @Get('outreach')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('prospectId') prospectId?: string, @Query('limit') limit?: string, @Query('offset') offset?: string) {
    const filters = { state: threadState(state), prospectId: prospectFilter(prospectId) };
    return this.outreach.list(tenant, id, filters, pageFrom(limit, offset));
  }

  @Get('outreach/:threadId')
  get(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string) {
    return this.outreach.get(tenant, id, threadId);
  }

  @Patch('outreach/:threadId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string,
    @Body(validate(UpdateOutreachThreadDto)) input: UpdateOutreachThreadDto) {
    return this.outreach.update(tenant, id, threadId, input);
  }

  @Post('outreach/:threadId/replies')
  recordReply(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string, @Body(validate(OutreachReplyDto)) input: OutreachReplyDto) {
    return this.outreach.recordReply(tenant, id, threadId, input);
  }

  @Delete('outreach/:threadId/replies/:replyId')
  deleteReply(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string, @Param('replyId', ParseUUIDPipe) replyId: string) {
    return this.outreach.deleteReply(tenant, id, threadId, replyId);
  }

  @Post('outreach/:threadId/follow-up') @HttpCode(200)
  followUp(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string) {
    return this.outreach.followUp(tenant, id, threadId);
  }

  @Post('outreach/:threadId/reply-draft') @HttpCode(200)
  replyDraft(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string) {
    return this.outreach.replyDraft(tenant, id, threadId);
  }

  @DemoUnavailable(demoMessages.outside)
  @Post('outreach/:threadId/check') @HttpCode(200)
  checkPlacement(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string) {
    return this.outreach.checkPlacement(tenant, id, threadId);
  }

  @Post('outreach/:threadId/redirect') @HttpCode(200)
  redirect(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('threadId', ParseUUIDPipe) threadId: string,
    @Body(validate(RedirectOutreachThreadDto)) input: RedirectOutreachThreadDto) {
    return this.outreach.redirect(tenant, id, threadId, input);
  }
}
