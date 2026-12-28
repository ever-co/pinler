import { BadRequestException, HttpException, Injectable, NotFoundException, ServiceUnavailableException, UnprocessableEntityException } from '@nestjs/common';
import {
  brokenLinks, canonicalCheck, crawlerToken, crawlerUserAgent, keywordDataConfigured, keywordOverview, keywordOverviewLimit,
  pageOutline, publicCheckLimits, PublicCheckError, publicTarget, readRobotsTxt, sitemapUrls,
} from '@ever-pinler/providers';
import { analyzeReadability } from './public-tools-readability.js';
import { robotsReport } from './public-tools-robots.js';
import { structuredData } from './public-tools-schema.js';
import { dailyLimitOf, PublicToolLimits, publicToolRules, type PublicToolKind } from './public-tools-limits.js';
import { askModel, modelConfig, readIdeas } from './public-tools-model.js';

export type TitleTone = 'informative' | 'question' | 'how-to' | 'list' | 'commercial' | 'comparison';
export const titleTones: TitleTone[] = ['informative', 'question', 'how-to', 'list', 'commercial', 'comparison'];
const toneBriefs: Record<TitleTone, string> = {
  informative: 'Plain and descriptive.',
  question: 'Phrased as the question a searcher asks.',
  'how-to': 'Starts with "How to" or describes the steps.',
  list: 'A numbered list title, with a realistic count.',
  commercial: 'For someone ready to choose or buy. Mentions the benefit, never a price or discount that was not given.',
  comparison: 'Compares options, for example "X vs Y" or "best X for Y", without naming brands that were not given.',
};
const titleRange = { min: 30, max: 60 };
const descriptionRange = { min: 120, max: 155 };

export class PublicToolRefused extends HttpException {
  constructor(status: number, message: string, readonly retryAfterSeconds: number) {
    super({ statusCode: status, message }, status);
  }
}

function enabled(): boolean {
  const value = (process.env.PINLER_PUBLIC_TOOLS ?? '').trim().toLowerCase();
  return !['off', 'false', '0', 'no'].includes(value);
}

// Lookups are charged to the operator's keyword data account, which research runs may already use,
// so the free tool stays off until the operator gives it a daily total of its own.
function keywordToolOn(): boolean {
  const limit = dailyLimitOf('keywords');
  const hasDailyTotal = limit !== null && limit > 0;
  return hasDailyTotal && keywordDataConfigured();
}

function withinRange(range: { min: number; max: number }) {
  return (text: string) => text.length >= range.min && text.length <= range.max;
}

@Injectable()
export class PublicToolsService {
  private readonly limits = new PublicToolLimits();

  catalog() {
    this.requireEnabled();
    const model = modelConfig() !== null;
    const keywords = keywordToolOn();
    const rule = (kind: PublicToolKind) => ({ perClient: publicToolRules[kind].perClient, windowMinutes: publicToolRules[kind].windowMs / 60_000 });
    return {
      tools: [
        { id: 'outline', available: true, limit: rule('check') },
        { id: 'sitemap-urls', available: true, limit: rule('check') },
        { id: 'canonical', available: true, limit: rule('check') },
        { id: 'broken-links-page', available: true, limit: rule('check') },
        { id: 'broken-links-site', available: true, limit: rule('site') },
        { id: 'robots-txt', available: true, limit: rule('check') },
        { id: 'structured-data', available: true, limit: rule('text') },
        { id: 'readability', available: true, limit: rule('text') },
        { id: 'title-ideas', available: model, limit: rule('model') },
        { id: 'meta-descriptions', available: model, limit: rule('model') },
        { id: 'keyword-difficulty', available: keywords, limit: rule('keywords') },
        { id: 'crawler', available: true, limit: null },
      ],
      limits: {
        linksPerPage: publicCheckLimits.linksPerPage,
        linksPerSite: publicCheckLimits.linksPerSite,
        sitePages: publicCheckLimits.sitePages,
        sitemapUrls: publicCheckLimits.sitemapUrls,
        keywords: keywordOverviewLimit,
      },
    };
  }

  crawler() {
    this.requireEnabled();
    const addresses = (process.env.PINLER_CRAWLER_ADDRESSES ?? '').split(',').map((value) => value.trim()).filter(Boolean);
    return {
      userAgent: crawlerUserAgent,
      robotsToken: crawlerToken,
      obeysRobotsTxt: true,
      maxCrawlDelaySeconds: 5,
      addresses,
    };
  }

  outline(client: string, url: string) {
    const target = this.target(url);
    return this.run('check', client, () => pageOutline(target));
  }

  sitemap(client: string, url: string) {
    const target = this.target(url);
    return this.run('check', client, () => sitemapUrls(target));
  }

  canonical(client: string, url: string) {
    const target = this.target(url);
    return this.run('check', client, () => canonicalCheck(target));
  }

  brokenLinks(client: string, url: string, scope: 'page' | 'site', pages?: number) {
    const target = this.target(url);
    let kind: PublicToolKind = 'check';
    if (scope === 'site') kind = 'site';
    return this.run(kind, client, () => brokenLinks(target, { scope, maxPages: pages }));
  }

  robotsTxt(client: string, input: { text?: string; url?: string; paths?: string[]; crawlers?: string[] }) {
    const fromText = input.text !== undefined;
    const fromSite = input.url !== undefined;
    if (fromText === fromSite) throw new BadRequestException('Send either the robots.txt text or a site address.');
    const options = { paths: input.paths, crawlers: input.crawlers };
    if (fromText) return this.run('text', client, async () => ({ source: null, ...robotsReport({ text: input.text!, ...options }) }));
    const target = this.target(input.url!);
    return this.run('check', client, async () => {
      const live = await readRobotsTxt(target);
      return { source: live.source, ...robotsReport({ text: live.text, ...options }) };
    });
  }

  structuredData(client: string, kind: 'article' | 'faq' | 'qa', fields: Record<string, unknown>) {
    return this.run('text', client, async () => structuredData(kind, fields));
  }

  readability(client: string, text: string) {
    return this.run('text', client, async () => analyzeReadability(text));
  }

  titleIdeas(client: string, input: { keyword: string; tone: TitleTone; audience?: string }) {
    const config = this.requireModel();
    const system = 'You write HTML title tags for web pages. Return only JSON shaped like {"ideas": ["..."]} with 8 titles. ' +
      'Each title is ' + titleRange.min + ' to ' + titleRange.max + ' characters, uses the keyword naturally, makes no promise the page may not keep, ' +
      'and has no quotes, emojis or invented numbers, prices or years. Write in the language of the keyword. Style: ' + toneBriefs[input.tone];
    let user = 'Keyword: ' + input.keyword;
    if (input.audience) user += '\nAudience: ' + input.audience;
    return this.run('model', client, async () => {
      const ideas = readIdeas(await this.ask(config, system, user), 8, withinRange(titleRange));
      return { keyword: input.keyword, tone: input.tone, range: titleRange, ideas };
    });
  }

  metaDescriptions(client: string, input: { title: string; keywords?: string; summary?: string }) {
    const config = this.requireModel();
    const system = 'You write meta descriptions for web pages. Return only JSON shaped like {"ideas": ["..."]} with 5 descriptions. ' +
      'Each is ' + descriptionRange.min + ' to ' + descriptionRange.max + ' characters, says what the page gives the reader, uses the main keyword once, ' +
      'is in active voice, and has no quotes, emojis or claims the page details do not support. Write in the language of the title.';
    let user = 'Page title: ' + input.title;
    if (input.keywords) user += '\nKeywords: ' + input.keywords;
    if (input.summary) user += '\nWhat the page covers: ' + input.summary;
    return this.run('model', client, async () => {
      const ideas = readIdeas(await this.ask(config, system, user), 5, withinRange(descriptionRange));
      return { title: input.title, range: descriptionRange, ideas };
    });
  }

  keywordDifficulty(client: string, input: { keywords: string[]; market?: string; language?: string }) {
    this.requireEnabled();
    if (!keywordToolOn()) throw new ServiceUnavailableException('Keyword data is not set up on this installation.');
    const keywords = [...new Set(input.keywords.map((keyword) => keyword.trim().toLowerCase()).filter(Boolean))];
    const market = { market: input.market ?? 'US', language: input.language ?? 'en' };
    return this.run('keywords', client, async () => {
      try {
        const overview = await keywordOverview(keywords, market);
        return { market: market.market, language: market.language, keywords: overview.keywords };
      } catch {
        throw new PublicCheckError('The keyword data supplier could not answer. Try again later.');
      }
    });
  }

  private async ask(config: NonNullable<ReturnType<typeof modelConfig>>, system: string, user: string) {
    try {
      return await askModel(config, system, user);
    } catch {
      throw new PublicCheckError('The writing model could not answer. Try again later.');
    }
  }

  private target(url: string) {
    this.requireEnabled();
    try {
      return publicTarget(url);
    } catch (error) {
      if (error instanceof PublicCheckError) throw new UnprocessableEntityException(error.message);
      throw error;
    }
  }

  private requireEnabled() {
    if (!enabled()) throw new NotFoundException('The free tools are turned off on this installation.');
  }

  private requireModel() {
    this.requireEnabled();
    const config = modelConfig();
    if (!config) throw new ServiceUnavailableException('Writing suggestions are not set up on this installation.');
    return config;
  }

  private async run<T>(kind: PublicToolKind, client: string, work: () => Promise<T>): Promise<T> {
    this.requireEnabled();
    const refusal = this.limits.take(kind, client);
    if (refusal) throw new PublicToolRefused(refusal.status, refusal.message, refusal.retryAfterSeconds);
    try {
      return await work();
    } catch (error) {
      if (error instanceof PublicCheckError) throw new UnprocessableEntityException(error.message);
      throw error;
    } finally {
      this.limits.release(kind);
    }
  }
}
