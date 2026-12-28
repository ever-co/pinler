import { isIP } from 'node:net';
import {
  ArgumentsHost, Body, CanActivate, Catch, Controller, ExceptionFilter, ExecutionContext, Get, Header, HttpCode, Inject, Injectable,
  Post, Query, UseFilters, UseGuards, createParamDecorator,
} from '@nestjs/common';
import { Transform } from 'class-transformer';
import { ArrayMaxSize, ArrayMinSize, IsArray, IsIn, IsInt, IsObject, IsOptional, IsString, Length, Matches, Max, Min, ValidateBy } from 'class-validator';
import type { NextFunction, Request, Response } from 'express';
import { IntegrationAccess, OpenToViewers, TenantGuard } from './access.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { validate } from './dto.js';
import { clientKey, networkOf } from './public-tools-limits.js';
import { PublicToolRefused, PublicToolsService, titleTones, type TitleTone } from './public-tools.service.js';

type CallerRequest = Request & { tenant?: string; visitor?: boolean; publicCaller?: string };
const trimmed = ({ value }: { value: unknown }) => {
  if (typeof value === 'string') return value.trim();
  return value;
};
const wholeNumber = ({ value }: { value: unknown }) => {
  if (typeof value === 'string' && /^\d{1,3}$/.test(value)) return Number(value);
  return value;
};

class UrlQuery {
  @IsString() @Length(1, 2048) @Transform(trimmed) url!: string;
}
class BrokenLinksQuery extends UrlQuery {
  @IsOptional() @IsIn(['page', 'site']) scope?: 'page' | 'site';
  @IsOptional() @Transform(wholeNumber) @IsInt() @Min(1) @Max(10) pages?: number;
}
class RobotsTxtInput {
  @IsOptional() @IsString() @Length(0, 512_000) text?: string;
  @IsOptional() @IsString() @Length(1, 2048) @Transform(trimmed) url?: string;
  @IsOptional() @IsArray() @ArrayMaxSize(20) @IsString({ each: true }) @Length(0, 2048, { each: true }) paths?: string[];
  @IsOptional() @IsArray() @ArrayMaxSize(20) @IsString({ each: true }) @Length(1, 80, { each: true }) crawlers?: string[];
}
// The same sizes the MCP tool allows. FAQ answers are scanned for HTML tags, so their length stays bounded.
const faqCaps = { items: 100, question: 400, answer: 5000 };
const qaCaps = { questionName: 400, questionText: 5000, answers: 50, answerText: 10_000 };
const structuredCapsMessage = 'Some fields are too long. An FAQ takes up to 100 pairs, with questions up to 400 characters and answers up to 5,000. ' +
  'A Q&A takes a question name up to 400 characters, question text up to 5,000, and up to 50 answers of up to 10,000 characters each.';

function fieldOf(value: unknown, key: string): unknown {
  if (value === null || typeof value !== 'object') return undefined;
  return (value as Record<string, unknown>)[key];
}

function listOf(value: unknown): unknown[] {
  if (Array.isArray(value)) return value;
  return [];
}

function fitsLength(value: unknown, max: number): boolean {
  if (typeof value !== 'string') return true;
  return value.length <= max;
}

function faqFits(fields: unknown): boolean {
  const items = listOf(fieldOf(fields, 'items'));
  if (items.length > faqCaps.items) return false;
  return items.every((item) => fitsLength(fieldOf(item, 'question'), faqCaps.question) && fitsLength(fieldOf(item, 'answer'), faqCaps.answer));
}

function qaFits(fields: unknown): boolean {
  const question = fieldOf(fields, 'question');
  const nameFits = fitsLength(fieldOf(question, 'name'), qaCaps.questionName);
  const textFits = fitsLength(fieldOf(question, 'text'), qaCaps.questionText);
  if (!nameFits || !textFits) return false;
  const answers = listOf(fieldOf(fields, 'answers'));
  if (answers.length > qaCaps.answers) return false;
  return answers.every((answer) => fitsLength(fieldOf(answer, 'text'), qaCaps.answerText));
}

function structuredFieldsFit(kind: unknown, fields: unknown): boolean {
  if (kind === 'faq') return faqFits(fields);
  if (kind === 'qa') return qaFits(fields);
  return true;
}

const FitsStructuredCaps = () => ValidateBy({
  name: 'fitsStructuredCaps',
  validator: {
    validate: (fields, args) => structuredFieldsFit(fieldOf(args?.object, 'kind'), fields),
    defaultMessage: () => structuredCapsMessage,
  },
});

class StructuredDataInput {
  @IsIn(['article', 'faq', 'qa']) kind!: 'article' | 'faq' | 'qa';
  @IsObject() @FitsStructuredCaps() fields!: Record<string, unknown>;
}
class ReadabilityInput {
  @IsString() @Length(1, 100_000) text!: string;
}
class TitleIdeasInput {
  @IsString() @Length(1, 80) @Transform(trimmed) keyword!: string;
  @IsOptional() @IsIn(titleTones) tone?: TitleTone;
  @IsOptional() @IsString() @Length(0, 80) @Transform(trimmed) audience?: string;
}
class MetaDescriptionsInput {
  @IsString() @Length(1, 120) @Transform(trimmed) title!: string;
  @IsOptional() @IsString() @Length(0, 160) @Transform(trimmed) keywords?: string;
  @IsOptional() @IsString() @Length(0, 1000) @Transform(trimmed) summary?: string;
}
class KeywordDifficultyInput {
  @IsArray() @ArrayMinSize(1) @ArrayMaxSize(10) @IsString({ each: true }) @Length(1, 80, { each: true }) keywords!: string[];
  @IsOptional() @Matches(/^[A-Z]{2}$/) market?: string;
  @IsOptional() @Matches(/^[a-z]{2}$/) language?: string;
}

function originAllowed(origin: string): boolean {
  const configured = process.env.PINLER_PUBLIC_TOOLS_ORIGINS ?? 'https://pinler.com,https://www.pinler.com';
  const allowed = configured.split(',').map((entry) => entry.trim()).filter(Boolean);
  return allowed.includes('*') || allowed.includes(origin);
}

// The website calls these routes from another origin. Browsers send no credentials with them.
export function publicToolsCors(req: Request, res: Response, next: NextFunction) {
  res.set('Cache-Control', 'no-store');
  // The catalog and crawler answers may be cached, so a copy made for one origin must not serve another.
  res.vary('Origin');
  const origin = req.get('origin');
  if (origin && originAllowed(origin)) {
    res.set('Access-Control-Allow-Origin', origin);
    res.set('Access-Control-Expose-Headers', 'Retry-After');
  }
  if (req.method !== 'OPTIONS') return next();
  res.set('Access-Control-Allow-Methods', 'GET, POST');
  res.set('Access-Control-Allow-Headers', 'Content-Type');
  res.set('Access-Control-Max-Age', '600');
  return res.sendStatus(204);
}

// Behind a proxy the visitor's address comes from a header the operator names, for example cf-connecting-ip.
function visitorAddress(req: Request): string {
  const header = process.env.PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER?.trim();
  if (header) {
    const claimed = lastEntry(req.get(header) ?? '');
    if (isIP(claimed)) return claimed;
  }
  return req.socket.remoteAddress || '127.0.0.1';
}

// A proxy appends the address it saw to a list such as x-forwarded-for, so only the last entry is its own.
// The entries before it are whatever the visitor sent.
function lastEntry(list: string): string {
  const entries = list.split(',');
  return entries[entries.length - 1]!.trim();
}

function networkCaller(request: CallerRequest) {
  return clientKey('network', networkOf(visitorAddress(request)));
}

// A signed-in caller, such as the MCP server acting for a workspace, is counted by workspace instead of by address.
// A visitor without an account still counts by address: a new visitor workspace brings no new allowance.
@Injectable()
export class PublicToolCaller implements CanActivate {
  constructor(@Inject(TenantGuard) private readonly tenants: TenantGuard) {}

  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest<CallerRequest>();
    if (!request.headers.authorization) {
      request.publicCaller = networkCaller(request);
      return true;
    }
    await this.tenants.canActivate(context);
    if (request.visitor) {
      request.publicCaller = networkCaller(request);
      return true;
    }
    request.publicCaller = clientKey('tenant', request.tenant!);
    return true;
  }
}

const Caller = createParamDecorator((_value: unknown, context: ExecutionContext) =>
  context.switchToHttp().getRequest<CallerRequest>().publicCaller!);

@Catch(PublicToolRefused)
class RefusalFilter implements ExceptionFilter {
  catch(error: PublicToolRefused, host: ArgumentsHost) {
    const res = host.switchToHttp().getResponse<Response>();
    res.set('Retry-After', String(error.retryAfterSeconds));
    res.status(error.getStatus()).json(error.getResponse());
  }
}

@DemoUnavailable(demoMessages.tools)
@Controller('v1/public-tools')
@UseGuards(PublicToolCaller)
@UseFilters(RefusalFilter)
export class PublicToolsController {
  constructor(@Inject(PublicToolsService) private readonly tools: PublicToolsService) {}

  @Get() @IntegrationAccess('read') @Header('Cache-Control', 'public, max-age=300')
  catalog() {
    return this.tools.catalog();
  }

  @Get('crawler') @IntegrationAccess('read') @Header('Cache-Control', 'public, max-age=300')
  crawler() {
    return this.tools.crawler();
  }

  @Get('outline') @IntegrationAccess('read')
  outline(@Caller() caller: string, @Query(validate(UrlQuery)) query: UrlQuery) {
    return this.tools.outline(caller, query.url);
  }

  @Get('sitemap-urls') @IntegrationAccess('read')
  sitemapUrls(@Caller() caller: string, @Query(validate(UrlQuery)) query: UrlQuery) {
    return this.tools.sitemap(caller, query.url);
  }

  @Get('canonical') @IntegrationAccess('read')
  canonical(@Caller() caller: string, @Query(validate(UrlQuery)) query: UrlQuery) {
    return this.tools.canonical(caller, query.url);
  }

  @Get('broken-links') @IntegrationAccess('read')
  brokenLinks(@Caller() caller: string, @Query(validate(BrokenLinksQuery)) query: BrokenLinksQuery) {
    return this.tools.brokenLinks(caller, query.url, query.scope ?? 'page', query.pages);
  }

  @Post('robots-txt') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  robotsTxt(@Caller() caller: string, @Body(validate(RobotsTxtInput)) input: RobotsTxtInput) {
    return this.tools.robotsTxt(caller, input);
  }

  @Post('structured-data') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  structuredData(@Caller() caller: string, @Body(validate(StructuredDataInput)) input: StructuredDataInput) {
    return this.tools.structuredData(caller, input.kind, input.fields);
  }

  @Post('readability') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  readability(@Caller() caller: string, @Body(validate(ReadabilityInput)) input: ReadabilityInput) {
    return this.tools.readability(caller, input.text);
  }

  @Post('title-ideas') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  titleIdeas(@Caller() caller: string, @Body(validate(TitleIdeasInput)) input: TitleIdeasInput) {
    return this.tools.titleIdeas(caller, { keyword: input.keyword, tone: input.tone ?? 'informative', audience: input.audience });
  }

  @Post('meta-descriptions') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  metaDescriptions(@Caller() caller: string, @Body(validate(MetaDescriptionsInput)) input: MetaDescriptionsInput) {
    return this.tools.metaDescriptions(caller, input);
  }

  @Post('keyword-difficulty') @HttpCode(200) @IntegrationAccess('read') @OpenToViewers(true)
  keywordDifficulty(@Caller() caller: string, @Body(validate(KeywordDifficultyInput)) input: KeywordDifficultyInput) {
    return this.tools.keywordDifficulty(caller, input);
  }
}
