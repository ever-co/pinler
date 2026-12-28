import { BadRequestException, ValidationPipe } from '@nestjs/common';
import { ArrayMaxSize, ArrayMinSize, IsArray, IsBoolean, IsEmail, IsFQDN, IsIn, IsInt, IsISO8601, IsObject, IsOptional, IsString, IsUrl, IsUUID, Length, Matches, Max, Min, ValidateIf } from 'class-validator';
import { productKinds } from '@ever-pinler/destinations';
import { rankingGoals, type RankingGoal } from './destinations.service.js';
import { actionStates, articleExtensions, campaignPaces, cmsConnectionKinds, cmsPublishModes, contentPeriods, pricingModels,
  priorities, watchKinds, type ArticleExtension, type CampaignPace, type CmsConnectionKind, type CmsPublishMode,
  type ContentPeriod } from './schema.js';
import { briefMaxLength, headlineMaxLength, slugMaxLength, slugPattern } from './content-rules.js';
import { articleSourceLimit, articleTitleMaxLength, markdownMaxLength, metaDescriptionMaxLength } from './article-checks.js';
import { Transform } from 'class-transformer';
import { pitchKinds, pitchLimits, pitchSendRoutes, type PitchKind, type PitchSendRoute } from './pitches.js';
import { pressReleaseKinds, pressReleaseLimits, type PressReleaseKind } from './press-releases.js';
import { workspaceRoles, type WorkspaceRole } from './auth-schema.js';
import { pageFieldLimit, pageHeadlineTemplateLength, pageMetaTemplateLength, pageRowsPerRequest } from './page-template.js';
import { toolHeightRange, toolHtmlMaxLength, toolTitleMaxLength } from './tool-checks.js';
import { buyerQuestionLimits } from './buyer-questions.js';
import { prospectLimits, prospectStates, targetingReasons, type ProspectState } from './prospects.js';
import { followUpRanges, outreachLimits, replyOrigins, settableThreadStates, type ReplyOrigin, type ThreadState }
  from './outreach.js';
import { toolDescriptionMaxLength } from './tool-prompt.js';

export class ProjectDto {
  @IsString() @Length(1, 160) @Transform(({ value }) => typeof value === 'string' ? value.trim() : value)
  name!: string;
  @IsFQDN() @Length(3, 253) @Transform(({ value }) => typeof value === 'string' ? value.trim().toLowerCase() : value)
  domain!: string;
  @IsOptional() @Matches(/^[A-Z]{2}$/)
  market?: string;
  @IsOptional() @Matches(/^[a-z]{2,3}(-[A-Z]{2})?$/)
  language?: string;
}
export class RunDto {
  @IsString() @Length(1, 96) @Matches(/^[a-z0-9][a-z0-9.-]*$/) providerId!: string;
  @IsString() @Length(1, 96) @Matches(/^[a-z0-9][a-z0-9.-]*$/) capability!: string;
  @IsObject() input!: Record<string, unknown>;
}
export class ScheduleDto extends RunDto {
  @IsInt() @Min(15) @Max(525600) intervalMinutes!: number;
}
export class ToggleScheduleDto {
  @IsBoolean() enabled!: boolean;
}
export class BriefDto {
  @IsUUID() runId!: string;
}
export class ProviderPatchDto {
  @ValidateIf((_dto, value) => value !== undefined) @IsBoolean() enabled?: boolean;
  @ValidateIf((_dto, value) => value !== undefined) @IsObject() credentials?: Record<string, string | null>;
}
export class OAuthCompleteDto {
  @IsString() @Length(32, 256) state!: string;
  @IsString() @Length(1, 4096) code!: string;
}
export class WatchItemDto extends RunDto {
  @IsString() @Length(1, 160) @Transform(({ value }) => typeof value === 'string' ? value.trim() : value) name!: string;
  @IsIn(watchKinds) kind!: typeof watchKinds[number];
}
export class WatchScheduleDto {
  @IsInt() @Min(15) @Max(525600) intervalMinutes!: number;
}
export class RankWatchDto {
  @IsString() @Length(1, 96) providerId!: string;
  @ValidateIf((_dto, value) => value !== undefined) @IsString() @Length(1, 80) device?: string;
}
export class ActionPatchDto {
  @ValidateIf((_dto, value) => value !== undefined) @IsIn(priorities) priority?: typeof priorities[number];
  @ValidateIf((_dto, value) => value !== undefined) @IsIn(actionStates) status?: typeof actionStates[number];
  @IsOptional() @IsString() @Length(1, 160) owner?: string | null;
  @IsOptional() @IsString() @Length(1, 1024) externalRef?: string | null;
  @IsOptional() @IsUUID() verificationRunId?: string | null;
}
// Explicit metatypes keep validation independent of compiler metadata emission.
export function validate<T>(expectedType: new () => T) {
  return new ValidationPipe({ expectedType, transform: true, whitelist: true, forbidNonWhitelisted: true,
    forbidUnknownValues: true, transformOptions: { enableImplicitConversion: false } });
}
export function idempotencyKey(value: string | undefined) {
  if (value === undefined) return null;
  if (!/^[A-Za-z0-9_:.\-]{1,160}$/.test(value)) throw new BadRequestException('Invalid Idempotency-Key.');
  return 'user:' + value;
}
const trimmed = ({ value }: { value: unknown }) => typeof value === 'string' ? value.trim() : value;
const githubRepositoryUrl = /^https:\/\/github\.com\/[A-Za-z0-9][A-Za-z0-9-]{0,38}\/(?!\.{1,2}\/?$)[A-Za-z0-9._-]{1,100}\/?$/;
export const profileSummaryMaxLength = 500;

export class ProductProfileDto {
  @IsString() @Length(1, 160) @Transform(trimmed) name!: string;
  @IsIn(productKinds) kind!: typeof productKinds[number];
  @IsString() @Length(1, profileSummaryMaxLength) @Transform(trimmed) summary!: string;
  @IsString() @Length(1, 2000) @Transform(trimmed) description!: string;
  @IsOptional() @IsUrl({ protocols: ['https'], require_protocol: true }) @Length(1, 2048) websiteUrl?: string | null;
  @IsOptional() @Matches(githubRepositoryUrl, { message: 'Give the repository as https://github.com/owner/name.' })
  repositoryUrl?: string | null;
  @IsOptional() @IsString() @Length(1, 80) @Transform(trimmed) license?: string | null;
  @IsIn(pricingModels) pricing!: typeof pricingModels[number];
  @IsBoolean() openSource!: boolean;
  @IsOptional() @IsArray() @ArrayMaxSize(12) @IsString({ each: true }) @Length(1, 60, { each: true }) categories?: string[];
}
const destinationId = /^(github|registry|directory|platform):[a-z0-9][a-z0-9._\/-]{0,158}$/;
export class PrepareSubmissionDto {
  @IsString() @Matches(destinationId) destinationId!: string;
  @IsOptional() @IsString() @Length(1, 160) section?: string;
}
export class SubmissionDraftDto {
  @IsOptional() @IsString() @Length(1, 160) section?: string | null;
  @IsOptional() @IsString() @Length(1, 1000) @Matches(/^[^\r\n]+$/, { message: 'Keep the entry on one line.' }) entry?: string | null;
}
export class ApproveSubmissionDto {
  @IsString() @Matches(/^[a-f0-9]{64}$/) contentHash!: string;
}
export class SubmissionCampaignDto {
  @IsOptional() @IsIn(rankingGoals) goal?: RankingGoal;
  @IsOptional() @IsInt() @Min(1) @Max(200) size?: number;
  @IsInt() @Min(1) @Max(100) paceCount!: number;
  @IsIn(campaignPaces) pacePer!: CampaignPace;
  @IsOptional() @IsBoolean() paused?: boolean;
}
export class CampaignTargetDto {
  @IsString() @Matches(destinationId) destinationId!: string;
  @IsIn(['approve', 'drop']) decision!: 'approve' | 'drop';
}
export class GitHubConnectionDto {
  @IsString() @Length(20, 255) @Matches(/^[A-Za-z0-9_]+$/, { message: 'Paste the token exactly as GitHub shows it.' }) token!: string;
}

export class SubmissionResultDto {
  @IsString() @Length(8, 500) url!: string;
  @IsOptional() @IsIn(['agent', 'manual']) route?: 'agent' | 'manual';
}
export class ReportShareDto {
  @IsOptional() @IsInt() @Min(1) @Max(720) hours?: number;
}
const trimmedList = ({ value }: { value: unknown }) => Array.isArray(value)
  ? value.map(item => typeof item === 'string' ? item.trim() : item)
  : value;
const linkRefreshPeriods = [0, 7, 30];
const domainList = ({ value }: { value: unknown }) => Array.isArray(value)
  ? value.map(item => typeof item === 'string' ? item.trim().toLowerCase() : item)
  : value;
export class ContentSettingsDto {
  @IsOptional() @IsString() @Length(0, 2000) @Transform(trimmed) audience?: string;
  @IsOptional() @IsArray() @ArrayMaxSize(50) @Transform(trimmedList) @IsString({ each: true }) @Length(1, 120, { each: true })
  cover?: string[];
  @IsOptional() @IsArray() @ArrayMaxSize(50) @Transform(trimmedList) @IsString({ each: true }) @Length(1, 120, { each: true })
  avoid?: string[];
  @IsOptional() @IsArray() @ArrayMaxSize(50) @Transform(trimmedList) @IsString({ each: true }) @Length(1, 253, { each: true })
  excludedCompetitors?: string[];
  @IsOptional() @Matches(/^[a-z]{2,3}(-[A-Z]{2})?$/) language?: string | null;
  @IsOptional() @IsInt() @Min(0) @Max(100) paceCount?: number;
  @IsOptional() @IsIn(contentPeriods) pacePeriod?: ContentPeriod;
  @IsOptional() @IsBoolean() autopilot?: boolean;
  @IsOptional() @IsBoolean() nofollowExternalLinks?: boolean;
  @IsOptional() @IsArray() @ArrayMaxSize(50) @Transform(domainList)
  @IsFQDN({}, { each: true, message: 'Enter each site as a domain name, such as example.org.' })
  followedDomains?: string[];
  @IsOptional() @IsIn(linkRefreshPeriods, { message: 'Read the pages again every 7 or 30 days, or 0 for never.' })
  linkRefreshDays?: number;
}
// Each headline is checked on its own, so one bad item is skipped with a reason instead of failing the batch.
export class AddContentHeadlinesDto {
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(100) @IsObject({ each: true }) headlines!: Record<string, unknown>[];
}
export class ContentHeadlineUpdateDto {
  @IsOptional() @IsString() @Length(1, headlineMaxLength) @Transform(trimmed) headline?: string;
  @IsOptional() @IsString() @Length(1, slugMaxLength) @Matches(slugPattern, { message: 'Use lowercase letters, digits and single hyphens in the slug.' })
  slug?: string;
  @IsOptional() @IsString() @Length(0, briefMaxLength) brief?: string | null;
  @IsOptional() @IsBoolean() prioritized?: boolean;
}
export class SuggestContentHeadlinesDto {
  @IsOptional() @IsInt() @Min(1) @Max(50) limit?: number;
}
const sourceUrl = { protocols: ['http', 'https'], require_protocol: true };
// Fields every article version carries. The title and slug default to the headline's.
class ArticleFieldsDto {
  @IsOptional() @IsString() @Length(1, articleTitleMaxLength) @Transform(trimmed) title?: string;
  @IsOptional() @IsString() @Length(1, slugMaxLength) @Matches(slugPattern, { message: 'Use lowercase letters, digits and single hyphens in the slug.' })
  slug?: string;
  @IsOptional() @IsArray() @ArrayMaxSize(articleSourceLimit) @IsUrl(sourceUrl, { each: true }) @Length(1, 2048, { each: true })
  sources?: string[];
  @IsOptional() @IsIn(['agent', 'manual']) origin?: 'agent' | 'manual';
}
export class SubmitArticleDraftDto extends ArticleFieldsDto {
  @IsString() @Length(0, metaDescriptionMaxLength) @Transform(trimmed) metaDescription!: string;
  @IsString() @Length(1, markdownMaxLength) markdown!: string;
}
export class ArticleUpdateDto extends ArticleFieldsDto {
  @IsInt() @Min(1) revision!: number;
  @IsOptional() @IsString() @Length(0, metaDescriptionMaxLength) @Transform(trimmed) metaDescription?: string;
  @IsOptional() @IsString() @Length(1, markdownMaxLength) markdown?: string;
}
export class ApproveArticleDto {
  @IsString() @Matches(/^[a-f0-9]{64}$/) contentHash!: string;
}
export class ArticleCoverDto {
  @IsInt() @Min(1) revision!: number;
  @IsString() @Length(1, 2048) @Transform(trimmed) page!: string;
  @IsString() @Transform(trimmed)
  @Length(1, 300, { message: 'Describe the cover image for people who cannot see it, in 300 characters at most.' })
  alt!: string;
  @IsOptional() @IsIn(['agent', 'manual']) origin?: 'agent' | 'manual';
}

export class ArticleToolDto {
  @IsInt() @Min(1) revision!: number;
  @IsString() @Transform(trimmed)
  @Length(1, toolTitleMaxLength, { message: 'Name the mini-tool in 120 characters at most. Screen readers read the name out.' })
  title!: string;
  @IsString() @Length(1, toolHtmlMaxLength, { message: 'Keep the mini-tool between 1 and 100,000 characters.' })
  html!: string;
  @IsOptional() @IsInt() @Min(toolHeightRange.min) @Max(toolHeightRange.max) height?: number;
  @IsOptional() @IsIn(['agent', 'manual']) origin?: 'agent' | 'manual';
}

export class WriteArticleToolDto {
  @IsString() @Matches(/^[a-z][a-z0-9-]{1,63}$/) writerId!: string;
  @IsString() @Transform(trimmed)
  @Length(1, toolDescriptionMaxLength, { message: 'Say what the mini-tool should do in 1 to 300 characters.' })
  description!: string;
  @IsOptional() @IsInt() @Min(toolHeightRange.min) @Max(toolHeightRange.max) height?: number;
}

export class PageSetDto {
  @IsString() @Length(1, 120) @Transform(trimmed) name!: string;
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(pageFieldLimit) @IsObject({ each: true }) fields!: Record<string, unknown>[];
  @IsString() @Length(1, pageHeadlineTemplateLength) headlineTemplate!: string;
  @IsOptional() @IsString() @Length(0, pageMetaTemplateLength) metaTemplate?: string;
  @IsString() @Length(1, markdownMaxLength) bodyTemplate!: string;
}
export class PageSetUpdateDto {
  @IsOptional() @IsString() @Length(1, 120) @Transform(trimmed) name?: string;
  @IsOptional() @IsArray() @ArrayMinSize(1) @ArrayMaxSize(pageFieldLimit) @IsObject({ each: true })
  fields?: Record<string, unknown>[];
  @IsOptional() @IsString() @Length(1, pageHeadlineTemplateLength) headlineTemplate?: string;
  @IsOptional() @IsString() @Length(0, pageMetaTemplateLength) metaTemplate?: string;
  @IsOptional() @IsString() @Length(1, markdownMaxLength) bodyTemplate?: string;
}
export class PageRowsDto {
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(pageRowsPerRequest) @IsObject({ each: true }) rows!: Record<string, unknown>[];
}
export class PagePreviewDto {
  @IsObject() values!: Record<string, unknown>;
}
export class MakePagesDto {
  @IsOptional() @IsArray() @ArrayMinSize(1) @ArrayMaxSize(pageRowsPerRequest) @IsUUID('all', { each: true }) rows?: string[];
}
export class SourcedHeadlineDto {
  @IsUUID() run!: string;
  @IsString() @Length(1, 2048) url!: string;
  @IsOptional() @IsString() headline?: string;
  @IsOptional() @IsString() brief?: string;
}

export class WriteArticleDto {
  @IsString() @Matches(/^[a-z][a-z0-9-]{1,63}$/) writerId!: string;
}

export class SubmissionSummaryDto extends WriteArticleDto {}

export class ContentWebhookDto {
  @IsString() @Length(1, 2048) @Transform(trimmed) url!: string;
}
export class ContentWebhookUpdateDto {
  @IsBoolean() enabled!: boolean;
}
function trimmedOrNull({ value }: { value: unknown }) {
  if (typeof value !== 'string') return value;
  const text = value.trim();
  if (!text) return null;
  return text;
}
export class ContentSiteDto {
  @IsOptional() @IsString() @Length(1, 2048) @Transform(trimmedOrNull) articleAddress?: string | null;
  @IsOptional() @IsBoolean() indexNow?: boolean;
}
export class LinkPageDto {
  @IsString() @Length(1, 2048) url!: string;
  @IsOptional() @IsString() @Length(1, 300) @Transform(trimmedOrNull) title?: string | null;
}
// A null title clears it, so the page is named by its address again.
export class LinkPageUpdateDto {
  @IsOptional() @IsBoolean() excluded?: boolean;
  @IsOptional() @ValidateIf((_, value) => value !== null) @IsString() @Length(1, 300) @Transform(trimmedOrNull)
  title?: string | null;
}
// The branch may be null: the repository's default branch at the time of each change.
export class ContentRepositoryDto {
  @IsOptional() @IsString() @Length(3, 140) repository?: string;
  @IsOptional() @ValidateIf((_, value) => value !== null) @IsString() @Length(1, 200) @Transform(trimmedOrNull)
  branch?: string | null;
  @IsOptional() @IsString() @Length(0, 300) folder?: string;
  @IsOptional() @IsIn(articleExtensions) extension?: ArticleExtension;
  @IsOptional() @IsBoolean() enabled?: boolean;
}

// The WordPress user name and application password, or the Ghost Admin API key, depending on the kind.
export class ContentCmsConnectionDto {
  @IsIn(cmsConnectionKinds) kind!: CmsConnectionKind;
  @IsString() @Length(1, 2048) @Transform(trimmed) siteUrl!: string;
  @IsOptional() @IsString() @Length(1, 200) @Transform(trimmed) user?: string;
  @IsOptional() @IsString() @Length(1, 200) password?: string;
  @IsOptional() @IsString() @Length(1, 200) @Transform(trimmed) key?: string;
  @IsOptional() @IsIn(cmsPublishModes) publishAs?: CmsPublishMode;
}
export class ContentCmsConnectionUpdateDto {
  @IsOptional() @IsBoolean() enabled?: boolean;
  @IsOptional() @IsIn(cmsPublishModes) publishAs?: CmsPublishMode;
  @IsOptional() @IsString() @Length(1, 200) @Transform(trimmed) user?: string;
  @IsOptional() @IsString() @Length(1, 200) password?: string;
  @IsOptional() @IsString() @Length(1, 200) @Transform(trimmed) key?: string;
}
export class WorkspaceRoleDto {
  @IsIn(workspaceRoles) role!: WorkspaceRole;
}
export class InvitationTokenDto {
  @IsString() @Matches(/^[A-Za-z0-9_-]{43}$/) token!: string;
}
export class BuyerQuestionsDto {
  @IsInt() @Min(0) revision!: number;
  @IsArray() @ArrayMaxSize(buyerQuestionLimits.questions, { message: 'Keep at most 50 buyer questions.' })
  @IsString({ each: true })
  @Length(1, buyerQuestionLimits.questionLength, { each: true, message: 'Keep each question between 1 and 300 characters.' })
  questions!: string[];
  @IsArray() @ArrayMaxSize(buyerQuestionLimits.competitors, { message: 'Name at most 10 competitors.' })
  @IsString({ each: true }) @Length(1, 253, { each: true }) competitors!: string[];
}
export class SuggestBuyerQuestionsDto {
  @IsOptional() @IsInt() @Min(1) @Max(buyerQuestionLimits.suggestions) limit?: number;
}
export class TrackBuyerQuestionsDto {
  @IsString() @Length(1, 96) @Matches(/^[a-z0-9][a-z0-9.-]*$/) providerId!: string;
  @IsOptional() @IsObject() options?: Record<string, unknown>;
  @IsInt() @Min(15) @Max(525600) intervalMinutes!: number;
  @IsOptional() @IsBoolean() confirm?: boolean;
  @IsOptional() @IsInt() @Min(0) revision?: number;
}
export class UpdateProspectDto {
  @IsIn(prospectStates) state!: ProspectState;
  @IsOptional() @IsString()
  @Length(1, prospectLimits.skipReason, { message: 'Keep the reason between 1 and 300 characters.' })
  @Transform(trimmed) skipReason?: string;
}
export class ImportProspectsDto {
  @IsArray() @ArrayMinSize(1, { message: 'Paste at least one address.' })
  @ArrayMaxSize(prospectLimits.imports, { message: 'Import at most 200 addresses at a time.' })
  @IsString({ each: true }) @Length(1, 2048, { each: true }) addresses!: string[];
  @IsOptional() @IsString() @Length(0, prospectLimits.note, { message: 'Keep the note under 300 characters.' })
  note?: string;
}
export class OutreachTargetingDto {
  @IsInt() @Min(0) revision!: number;
  @IsArray() @IsIn(targetingReasons, { each: true }) skipReasons!: string[];
  @IsArray() @ArrayMaxSize(prospectLimits.languages, { message: 'Keep at most 20 languages.' })
  @IsString({ each: true }) @Length(2, 3, { each: true }) languages!: string[];
}
export class BlockDomainsDto {
  @IsArray() @ArrayMinSize(1, { message: 'Give at least one domain.' })
  @ArrayMaxSize(prospectLimits.blockedDomains, { message: 'Block at most 500 domains.' })
  @IsString({ each: true }) @Length(1, 253, { each: true }) domains!: string[];
}
const pitchAddress = { protocols: ['https', 'http'], require_protocol: true };
export class OutreachSenderDto {
  @IsString() @Transform(trimmed)
  @Length(1, pitchLimits.senderName, { message: 'Give the sender\'s name in up to 120 characters.' }) name!: string;
  @IsOptional() @IsString() @Length(1, pitchLimits.company) @Transform(trimmedOrNull) company?: string | null;
  @IsOptional() @IsString() @Length(1, pitchLimits.postalAddress, { message: 'Keep the postal address under 300 characters.' })
  @Transform(trimmedOrNull) postalAddress?: string | null;
  @IsOptional() @IsString() @Length(1, pitchLimits.optOut, { message: 'Keep the opt-out line under 300 characters.' })
  @Transform(trimmedOrNull) optOut?: string | null;
}
export class PreparePitchDto {
  @IsUUID() prospectId!: string;
  @IsOptional() @IsIn(pitchKinds) kind?: PitchKind;
  @IsOptional() @IsEmail({}, { message: 'Give the recipient as an e-mail address.' }) @Transform(trimmed) recipient?: string;
  @IsOptional() @IsString() @Length(1, pitchLimits.recipientName) @Transform(trimmedOrNull) recipientName?: string | null;
  @IsOptional() @IsUrl(pitchAddress, { message: 'Give the page you propose as a web address.' }) targetUrl?: string;
}
export class UpdatePitchDto {
  @IsInt() @Min(1) revision!: number;
  @IsOptional() @IsIn(pitchKinds) kind?: PitchKind;
  // null clears the recipient; leaving it out keeps it.
  @IsOptional() @IsEmail({}, { message: 'Give the recipient as an e-mail address.' }) @Transform(trimmedOrNull)
  recipient?: string | null;
  @IsOptional() @IsString() @Length(1, pitchLimits.recipientName) @Transform(trimmedOrNull) recipientName?: string | null;
  @IsOptional() @IsUrl(pitchAddress, { message: 'Give the page you propose as a web address.' }) targetUrl?: string;
  @IsOptional() @IsString() @Length(0, pitchLimits.subject, { message: 'Keep the subject under 200 characters.' })
  subject?: string;
  @IsOptional() @IsString() @Length(0, pitchLimits.body, { message: 'Keep the pitch under 5000 characters.' })
  body?: string;
}
export class PitchDraftDto {
  @IsInt() @Min(1) revision!: number;
  @IsString() @Length(1, pitchLimits.subject, { message: 'Keep the subject between 1 and 200 characters.' })
  subject!: string;
  @IsString() @Length(1, pitchLimits.body, { message: 'Keep the pitch between 1 and 5000 characters.' }) body!: string;
}
export class WritePitchDto {
  @IsString() @Matches(/^[a-z][a-z0-9-]{1,63}$/) writerId!: string;
}
export class ApprovePitchDto {
  @IsString() @Matches(/^[a-f0-9]{64}$/) contentHash!: string;
}
// Each entry is checked on its own, so one stale or unknown pitch is skipped with a reason instead of failing the batch.
export class ApprovePitchesDto {
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(50) @IsObject({ each: true }) pitches!: Record<string, unknown>[];
}
export class PitchSentDto {
  @IsString() @Matches(/^[a-f0-9]{64}$/) contentHash!: string;
  @IsIn(pitchSendRoutes) via!: PitchSendRoute;
  @IsOptional() @IsString() @Length(1, pitchLimits.note, { message: 'Keep the note under 300 characters.' })
  @Transform(trimmedOrNull) note?: string | null;
}
export class SkipPitchDto {
  @IsString() @Transform(trimmed)
  @Length(1, pitchLimits.skipReason, { message: 'Say why you skip it, in up to 300 characters.' }) reason!: string;
}
const given = (_dto: object, value: unknown) => value !== undefined;
export class CreatePressReleaseDto {
  @IsIn(pressReleaseKinds) kind!: PressReleaseKind;
  @ValidateIf(given) @IsString() @Length(1, pressReleaseLimits.headline) @Transform(trimmed) headline?: string;
}
// Leaving a field out keeps it. null clears the subheading, the date and the contact address.
export class UpdatePressReleaseDto {
  @IsInt() @Min(1) revision!: number;
  @ValidateIf(given) @IsIn(pressReleaseKinds) kind?: PressReleaseKind;
  @ValidateIf(given) @IsString() @Length(0, pressReleaseLimits.headline) @Transform(trimmed) headline?: string;
  @IsOptional() @IsString() @Length(1, pressReleaseLimits.subheading) @Transform(trimmedOrNull) subheading?: string | null;
  @ValidateIf(given) @IsString() @Length(0, pressReleaseLimits.city) @Transform(trimmed) city?: string;
  @IsOptional() @IsISO8601({ strict: true }) @Matches(/^\d{4}-\d{2}-\d{2}$/, { message: 'Give the release date as YYYY-MM-DD.' })
  releaseDate?: string | null;
  @ValidateIf(given) @IsString()
  @Length(0, pressReleaseLimits.body, { message: 'Keep the announcement under 12000 characters.' }) body?: string;
  @ValidateIf(given) @IsArray() @ArrayMaxSize(pressReleaseLimits.quotes, { message: 'Use at most 5 quotes.' })
  @IsObject({ each: true }) quotes?: Record<string, unknown>[];
  @ValidateIf(given) @IsArray() @ArrayMaxSize(pressReleaseLimits.evidence, { message: 'Add at most 10 pages.' })
  @IsUrl(pitchAddress, { each: true, message: 'Give each page as a web address.' }) @Length(1, 2048, { each: true }) evidence?: string[];
  @ValidateIf(given) @IsString() @Length(0, pressReleaseLimits.about) @Transform(trimmed) about?: string;
  @ValidateIf(given) @IsString() @Length(0, pressReleaseLimits.contactName) @Transform(trimmed) contactName?: string;
  @IsOptional() @IsEmail({}, { message: 'Give the press contact an e-mail address.' }) @Transform(trimmedOrNull)
  contactEmail?: string | null;
}
export class ApprovePressReleaseDto {
  @IsString() @Matches(/^[a-f0-9]{64}$/) contentHash!: string;
}
export class UpdateOutreachThreadDto {
  @IsInt() @Min(1) revision!: number;
  @IsOptional()
  @IsIn(settableThreadStates, { message: 'Give state as sent, replied, needs-you, agreed, live, removed, declined or '
    + 'no-answer. To write to another address, redirect the thread.' })
  state?: ThreadState;
  // null clears the note; leaving it out keeps it.
  @IsOptional() @IsString() @Length(1, outreachLimits.note, { message: 'Keep the note under 300 characters.' })
  @Transform(trimmedOrNull) note?: string | null;
  // null clears the page; leaving it out keeps it.
  @IsOptional() @IsUrl(pitchAddress, { message: 'Give the page that carries the mention as a web address.' })
  @Length(1, 2048) @Transform(trimmedOrNull) placementUrl?: string | null;
}
export class OutreachReplyDto {
  @IsString() @Transform(trimmed)
  @Length(1, outreachLimits.replyText, { message: 'Paste the reply, in up to 20,000 characters.' }) text!: string;
  @IsOptional() @IsIn(replyOrigins) origin?: ReplyOrigin;
  @IsOptional() @IsISO8601({ strict: true }, { message: 'Give when the reply arrived as a date and time.' })
  receivedAt?: string;
}
export class RedirectOutreachThreadDto {
  @IsEmail({}, { message: 'Give the new recipient as an e-mail address.' }) @Transform(trimmed) recipient!: string;
  @IsOptional() @IsString() @Length(1, pitchLimits.recipientName) @Transform(trimmedOrNull) recipientName?: string | null;
}
const followUpDays = { message: 'Wait between 2 and 30 days before a follow-up.' };
const followUpLimit = { message: 'Send 0, 1 or 2 follow-ups at most.' };
export class FollowUpSettingsDto {
  @IsInt(followUpDays) @Min(followUpRanges.days.min, followUpDays) @Max(followUpRanges.days.max, followUpDays)
  days!: number;
  @IsInt(followUpLimit) @Min(followUpRanges.limit.min, followUpLimit) @Max(followUpRanges.limit.max, followUpLimit)
  limit!: number;
}
