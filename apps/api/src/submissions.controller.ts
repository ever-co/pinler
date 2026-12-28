import { Body, Controller, Get, Headers, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, Put, Query, UseGuards } from '@nestjs/common';
import { Tenant, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { DestinationsService, goalFrom } from './destinations.service.js';
import { ApproveSubmissionDto, CampaignTargetDto, idempotencyKey, PrepareSubmissionDto, ProductProfileDto, SubmissionCampaignDto,
  SubmissionDraftDto, SubmissionResultDto, SubmissionSummaryDto, validate } from './dto.js';
import { ProductProfilesService, profileView } from './product-profiles.service.js';
import { pageFrom } from './research.service.js';
import { SubmissionCampaignsService } from './submission-campaigns.service.js';
import { SubmissionTracker } from './submission-tracker.js';
import { SubmissionsService } from './submissions.service.js';

@Controller('v1/destinations')
@UseGuards(TenantGuard)
export class DestinationsController {
  constructor(@Inject(DestinationsService) private readonly destinations: DestinationsService) {}

  @Get()
  search(@Query('q') query?: string, @Query('kind') kind?: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.destinations.search(pageFrom(limit, offset), query, kind);
  }

  // Destination ids hold a colon and slashes, so they travel as a query value.
  @Get('lookup')
  lookup(@Query('id') id?: string) {
    return this.destinations.read(id ?? '');
  }
}

@Controller('v1/projects/:id')
@UseGuards(TenantGuard)
export class SubmissionsController {
  constructor(@Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(DestinationsService) private readonly destinations: DestinationsService,
    @Inject(SubmissionsService) private readonly submissions: SubmissionsService,
    @Inject(SubmissionCampaignsService) private readonly campaigns: SubmissionCampaignsService,
    @Inject(SubmissionTracker) private readonly tracker: SubmissionTracker) {}

  @Get('profile')
  async profile(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return profileView(await this.profiles.read(tenant, id));
  }

  @Put('profile')
  async saveProfile(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(ProductProfileDto)) input: ProductProfileDto) {
    return profileView(await this.profiles.save(tenant, id, input));
  }

  @DemoUnavailable(demoMessages.github)
  @Post('profile/facts') @HttpCode(200)
  async refreshFacts(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return profileView(await this.profiles.refreshFacts(tenant, id));
  }

  @Get('destination-recommendations')
  recommend(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string, @Query('goal') goal?: string) {
    return this.destinations.recommend(tenant, id, pageFrom(limit, offset), goalFrom(goal));
  }

  @Get('destination-candidates')
  candidates(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.destinations.candidates(tenant, id, pageFrom(limit, offset));
  }

  @Get('submission-campaign')
  campaign(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.campaigns.read(tenant, id);
  }

  @Put('submission-campaign')
  saveCampaign(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(SubmissionCampaignDto)) input: SubmissionCampaignDto) {
    return this.campaigns.save(tenant, id, input);
  }

  @Post('submission-campaign/targets') @HttpCode(200)
  decideTarget(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(CampaignTargetDto)) input: CampaignTargetDto) {
    return this.campaigns.decide(tenant, id, input);
  }

  @Post('submission-campaign/approve-all') @HttpCode(200)
  approveTargets(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.campaigns.approveAll(tenant, id);
  }

  @Get('destination-candidates/lists')
  linkedLists(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.destinations.linkedLists(tenant, id, pageFrom(limit, offset));
  }

  @DemoUnavailable(demoMessages.github)
  @Post('submissions')
  prepare(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Body(validate(PrepareSubmissionDto)) input: PrepareSubmissionDto, @Headers('idempotency-key') key?: string) {
    return this.submissions.prepare(tenant, id, input, idempotencyKey(key));
  }

  @Get('submissions')
  list(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('state') state?: string,
    @Query('limit') limit?: string, @Query('offset') offset?: string) {
    return this.submissions.list(tenant, id, pageFrom(limit, offset), state);
  }

  @Get('submissions/summary')
  summary(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string) {
    return this.submissions.summary(tenant, id);
  }

  @Get('submissions/report')
  report(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string, @Query('limit') limit?: string,
    @Query('offset') offset?: string) {
    return this.submissions.report(tenant, id, pageFrom(limit, offset));
  }

  @Get('submissions/:submissionId')
  read(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.read(tenant, id, submissionId);
  }

  @DemoUnavailable(demoMessages.github)
  @Patch('submissions/:submissionId')
  update(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string, @Body(validate(SubmissionDraftDto)) input: SubmissionDraftDto) {
    return this.submissions.updateDraft(tenant, id, submissionId, input);
  }

  @DemoUnavailable(demoMessages.writing)
  @Post('submissions/:submissionId/summary-suggestion') @HttpCode(200)
  suggestSummary(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string, @Body(validate(SubmissionSummaryDto)) input: SubmissionSummaryDto) {
    return this.submissions.suggestSummary(tenant, id, submissionId, input.writerId);
  }

  @Post('submissions/:submissionId/approve') @HttpCode(200)
  approve(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string, @Body(validate(ApproveSubmissionDto)) input: ApproveSubmissionDto) {
    return this.submissions.approve(tenant, id, submissionId, input);
  }

  @Get('submissions/:submissionId/handoff')
  handoff(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.handoff(tenant, id, submissionId);
  }

  @Get('submissions/:submissionId/replacements')
  replacements(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.destinations.replacements(tenant, id, submissionId);
  }

  @Post('submissions/:submissionId/result') @HttpCode(200)
  recordResult(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string, @Body(validate(SubmissionResultDto)) input: SubmissionResultDto) {
    return this.submissions.recordResult(tenant, id, submissionId, input);
  }

  @DemoUnavailable(demoMessages.github)
  @Post('submissions/:submissionId/send') @HttpCode(200)
  async send(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    const sending = await this.submissions.requestSend(tenant, id, submissionId);
    void this.tracker.wake();
    return sending;
  }

  @DemoUnavailable(demoMessages.github)
  @Post('submissions/:submissionId/check') @HttpCode(200)
  check(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.check(tenant, id, submissionId);
  }

  @DemoUnavailable(demoMessages.github)
  @Post('submissions/:submissionId/refresh') @HttpCode(200)
  refresh(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.refresh(tenant, id, submissionId);
  }

  @Post('submissions/:submissionId/withdraw') @HttpCode(200)
  withdraw(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.withdraw(tenant, id, submissionId);
  }

  @Post('submissions/:submissionId/skip') @HttpCode(200)
  skip(@Tenant() tenant: string, @Param('id', ParseUUIDPipe) id: string,
    @Param('submissionId', ParseUUIDPipe) submissionId: string) {
    return this.submissions.skip(tenant, id, submissionId);
  }
}
