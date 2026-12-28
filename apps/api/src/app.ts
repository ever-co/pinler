import 'reflect-metadata';
import { Controller, Get, Header, Module } from '@nestjs/common';
import { readFile } from 'node:fs/promises';
import { APP_GUARD, NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import { TenantGuard } from './access.js';
import { BrowserAuth } from './browser-auth.js';
import { AnonymousWorkspaces } from './anonymous-workspaces.js';
import { IntegrationKeys } from './integration-keys.js';
import { BrowserAuthController } from './browser-auth.controller.js';
import { SavedViewsController } from './saved-views.controller.js';
import { SavedViewsService } from './saved-views.service.js';
import { ResearchDatabase } from './database.js';
import { ResearchController } from './controller.js';
import { ProviderGateway } from './provider-gateway.js';
import { ResearchService } from './research.service.js';
import { ResearchWorker } from './worker.service.js';
import { PlansController } from './plans.controller.js';
import { PlansService } from './plans.service.js';
import { RankWatchService } from './rank-watch.service.js';
import { DashboardService } from './dashboard.service.js';
import { AnswerCohortsService } from './answer-cohorts.service.js';
import { UsageService } from './usage.service.js';
import { ConnectionsService } from './connections.service.js';
import { ConnectionsController } from './connections.controller.js';
import { GoogleOAuthService } from './google-oauth.service.js';
import { CredentialVault } from './credential-vault.js';
import { ProjectReportsController } from './project-reports.controller.js';
import { ProjectReports } from './project-reports.service.js';
import { AgencyReports } from './agency-reports.service.js';
import { AgencyReportsController, SharedAgencyController } from './agency-reports.controller.js';
import { AuditCampaignController, AuditHistoryController } from './audit-history.controller.js';
import { AuditCampaignService } from './audit-campaign.service.js';
import { AuditHistoryService } from './audit-history.service.js';
import { AlertsController } from './alerts.controller.js';
import { AlertWorker } from './alert-worker.js';
import { AlertSinks } from './alert-sinks.js';
import { PacksController } from './packs.controller.js';
import { PacksService } from './packs.service.js';
import { GitHubAccount } from './github-account.js';
import { GitHubConnectionController, GitHubConnectionService } from './github-connection.js';
import { GitHubReader } from './github-reader.js';
import { ListingReader } from './listing-reader.js';
import { RegistryReader } from './registry-reader.js';
import { ProductProfilesService } from './product-profiles.service.js';
import { DestinationsService } from './destinations.service.js';
import { SubmissionCampaignsService } from './submission-campaigns.service.js';
import { SubmissionsService } from './submissions.service.js';
import { SubmissionDigest } from './submission-digest.js';
import { SubmissionTracker } from './submission-tracker.js';
import { DestinationsController, SubmissionsController } from './submissions.controller.js';
import { SharedSubmissionReportController, SubmissionReportShareController } from './submission-report-shares.controller.js';
import { SubmissionReportShares } from './submission-report-shares.js';
import { ListingBadgeController, SharedListingBadgeController } from './listing-badges.controller.js';
import { ListingBadges } from './listing-badges.js';
import { PressReleasesController } from './press-releases.controller.js';
import { PressReleasesService } from './press-releases.service.js';
import { PublicToolCaller, publicToolsCors, PublicToolsController } from './public-tools.controller.js';
import { PublicToolsService } from './public-tools.service.js';
import { ContentPlanService } from './content-plan.service.js';
import { ContentController } from './content.controller.js';
import { ContentArticlesService } from './content-articles.service.js';
import { ContentArticlesController } from './content-articles.controller.js';
import { ContentWriter, ContentWritingService } from './content-writing.service.js';
import { ContentWritingController } from './content-writing.controller.js';
import { ContentToolWriter, ContentToolWritingService } from './content-tool-writing.service.js';
import { ContentPublishingService } from './content-publishing.service.js';
import { ContentPublishingController } from './content-publishing.controller.js';
import { ContentDeliverer, ContentDeliveryService } from './content-delivery.service.js';
import { ContentWebhooksService } from './content-webhooks.service.js';
import { ContentWebhooksController } from './content-webhooks.controller.js';
import { ContentSiteService } from './content-site.service.js';
import { ContentIndexChecksService, ContentIndexInspector } from './content-index-checks.service.js';
import { ContentIndexer, ContentIndexingService } from './content-indexing.service.js';
import { ContentSiteController } from './content-site.controller.js';
import { ContentRepositoryController } from './content-repository.controller.js';
import { ContentRepositoryService } from './content-repository.service.js';
import { ContentRepositoryPublisher, ContentRepositorySyncService } from './content-repository-sync.js';
import { ContentCmsController } from './content-cms.controller.js';
import { ContentCmsService } from './content-cms.service.js';
import { ContentCmsPublisher, ContentCmsSyncService } from './content-cms-sync.js';
import { ContentLinkPagesService } from './content-link-pages.service.js';
import { ContentLinkScheduler, ContentLinkScheduleService } from './content-link-schedule.js';
import { ContentUpdatesService } from './content-updates.service.js';
import { ContentLinksController } from './content-links.controller.js';
import { ContentCoversController } from './content-covers.controller.js';
import { ContentToolsController } from './content-tools.controller.js';
import { BuyerQuestionsController } from './buyer-questions.controller.js';
import { BuyerQuestionsService } from './buyer-questions.service.js';
import { OutreachController } from './outreach.controller.js';
import { OutreachService } from './outreach.service.js';
import { PlacementTracker } from './placement-tracker.js';
import { PitchesController } from './pitches.controller.js';
import { PitchesService, PitchWriter } from './pitches.service.js';
import { ProspectsController } from './prospects.controller.js';
import { ProspectsService } from './prospects.service.js';
import { ContentCoversService } from './content-covers.service.js';
import { ContentVideosController } from './content-videos.controller.js';
import { ContentVideosService } from './content-videos.service.js';
import { ContentSourcesController } from './content-sources.controller.js';
import { ContentSourcesService } from './content-sources.service.js';
import { ContentPageSetsController } from './content-page-sets.controller.js';
import { ContentPageSetsService } from './content-page-sets.service.js';
import { ProjectOwnershipController } from './project-ownership.controller.js';
import { ProjectOwnershipService } from './project-ownership.service.js';
import { ContentExportController } from './content-export.controller.js';
import { ContentExportService } from './content-export.service.js';
import { WorkspaceMembers } from './workspace-members.js';
import { WorkspaceInvitations } from './workspace-invitations.js';
import { WorkspaceController } from './workspace.controller.js';
import { DemoGuard, DemoMode } from './demo.js';
import { DemoController } from './demo.controller.js';
import { DemoWorkspaces } from './demo-workspaces.service.js';

@Controller()
class HealthController {
  @Get('health')
  health() { return { status: 'ok' }; }

  @Get('openapi.yaml')
  @Header('Content-Type', 'application/yaml; charset=utf-8')
  spec() { return readFile(new URL('../openapi.yaml', import.meta.url), 'utf8'); }
}

@Module({
  controllers: [BrowserAuthController, PacksController, SavedViewsController, HealthController, ResearchController, PlansController, ConnectionsController, AuditHistoryController, AuditCampaignController,
    ProjectReportsController, AgencyReportsController, SharedAgencyController, AlertsController, DestinationsController,
    // Before SubmissionsController, whose route for one submission would read "badge" as an id.
    ListingBadgeController, SubmissionsController, SubmissionReportShareController, SharedSubmissionReportController, SharedListingBadgeController,
    GitHubConnectionController, PressReleasesController,
    ContentController, ContentArticlesController, ContentWritingController,
    ContentPublishingController, ContentWebhooksController, ContentSiteController,
    ContentRepositoryController, ContentCmsController, ContentLinksController, ContentCoversController, ContentToolsController,
    ContentVideosController, ContentSourcesController, ContentPageSetsController, ProjectOwnershipController,
    ContentExportController, WorkspaceController, BuyerQuestionsController, ProspectsController,
    PitchesController, OutreachController, PublicToolsController, DemoController],
  providers: [BrowserAuth, IntegrationKeys, AnonymousWorkspaces, PacksService, SavedViewsService, TenantGuard, ProviderGateway, ResearchService, ResearchWorker, PlansService, DashboardService, UsageService,
    ConnectionsService, CredentialVault, GoogleOAuthService, AnswerCohortsService, AuditHistoryService, AuditCampaignService, ProjectReports, AgencyReports,
    AlertWorker, AlertSinks, RankWatchService, GitHubReader, ProductProfilesService, DestinationsService, SubmissionsService, SubmissionReportShares,
    ListingBadges, PressReleasesService, SubmissionCampaignsService, SubmissionTracker, SubmissionDigest, GitHubAccount, GitHubConnectionService, RegistryReader, ListingReader,
    ContentPlanService, ContentArticlesService, ContentWritingService, ContentWriter, ContentToolWritingService,
    ContentToolWriter, ContentPublishingService, ContentWebhooksService,
    ContentDeliveryService, ContentDeliverer, ContentSiteService, ContentIndexingService, ContentIndexer,
    ContentRepositoryService, ContentRepositorySyncService, ContentRepositoryPublisher, ContentCmsService,
    ContentCmsSyncService, ContentCmsPublisher, ContentIndexChecksService, ContentIndexInspector, ContentLinkPagesService,
    ContentLinkScheduleService, ContentLinkScheduler, ContentUpdatesService, ContentCoversService, ContentVideosService, ContentSourcesService,
    ContentPageSetsService, ProjectOwnershipService,
    ContentExportService, WorkspaceMembers, WorkspaceInvitations, BuyerQuestionsService, ProspectsService, PitchesService, PitchWriter,
    OutreachService, PlacementTracker, PublicToolsService, PublicToolCaller,
    DemoMode, DemoWorkspaces, { provide: APP_GUARD, useClass: DemoGuard },
    { provide: ResearchDatabase, useFactory: () => ResearchDatabase.connect() }],
})
export class AppModule {}

export async function createApp() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { bodyParser: false, abortOnError: false });
  app.useBodyParser('json', { limit: '2mb' });
  app.disable('x-powered-by');
  app.use('/v1/public-tools', publicToolsCors);
  app.enableShutdownHooks();
  return app;
}
