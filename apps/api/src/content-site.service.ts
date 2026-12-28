import { BadRequestException, ConflictException, Inject, Injectable } from '@nestjs/common';
import { eq } from 'drizzle-orm';
import { checkIndexNowKey, indexNowKeyLocation, matchesHost, newIndexNowKey } from '@ever-pinler/providers';
import { ResearchDatabase } from './database.js';
import type { ContentSiteDto } from './dto.js';
import { ResearchService } from './research.service.js';
import { contentSites } from './schema.js';

type SiteRow = typeof contentSites.$inferSelect;
type Reader = Pick<ResearchDatabase['db'], 'select'>;

const slugToken = '{slug}';
const sampleSlug = 'pinler-sample-slug';

// The part of the article address before the slug, which every article address starts with.
export function articleAddressPrefix(address: string) {
  const [prefix = ''] = address.split(slugToken);
  return prefix;
}

export function articleUrl(address: string, slug: string) {
  return address.split(slugToken).join(slug);
}

// The address of an article on the project's site, or null while the project has not said where articles live.
export function siteArticleUrl(site: Pick<SiteRow, 'articleAddress'> | undefined, slug: string) {
  if (!site?.articleAddress) return null;
  return articleUrl(site.articleAddress, slug);
}

export async function siteOf(db: Reader, projectId: string) {
  const [row] = await db.select().from(contentSites).where(eq(contentSites.projectId, projectId));
  return row;
}

function checkedAddress(value: string, domain: string) {
  const tokens = value.split(slugToken).length - 1;
  if (tokens !== 1) throw new BadRequestException('Put {slug} once in the address, where the article slug goes.');
  let url: URL;
  try {
    url = new URL(articleUrl(value, sampleSlug));
  } catch {
    throw new BadRequestException('Enter the full address, starting with https://.');
  }
  const web = url.protocol === 'https:' || url.protocol === 'http:';
  if (!web) throw new BadRequestException('The address must start with https:// or http://.');
  if (!matchesHost(url.hostname, domain.toLowerCase())) {
    throw new BadRequestException('Use an address on ' + domain + ', the domain of this project.');
  }
  const carriesExtras = url.port !== '' || url.username !== '' || url.password !== '';
  if (carriesExtras) throw new BadRequestException('Leave the port, user name and password out of the address.');
  if (url.hash !== '') throw new BadRequestException('Leave the part after # out of the address.');
  const slugInHost = url.hostname.includes(sampleSlug);
  const slugInPath = occurrences(url.pathname + url.search, sampleSlug) === 1;
  if (slugInHost || !slugInPath) throw new BadRequestException('Put {slug} in the path of the address.');
  // Stored the way the check read it, so every site and search engine reads the same host and path.
  return url.href.split(sampleSlug).join(slugToken);
}

function occurrences(text: string, part: string) {
  return text.split(part).length - 1;
}

// Search engines look for the key at the root of the host the articles live on.
export function keyLocationOf(site: Pick<SiteRow, 'articleAddress' | 'indexNowKey'>) {
  if (!site.articleAddress || !site.indexNowKey) return null;
  const origin = new URL(articleUrl(site.articleAddress, sampleSlug)).origin;
  return indexNowKeyLocation(origin, site.indexNowKey);
}

const emptySite = { articleAddress: null, indexNow: false, indexNowKey: null, keyLocation: null, updatedAt: null };
const noKeyMessage = 'Turn IndexNow on first. Pinler then makes the key to put on your site.';

function siteView(row: SiteRow) {
  return { articleAddress: row.articleAddress, indexNow: row.indexNow, indexNowKey: row.indexNowKey,
    keyLocation: keyLocationOf(row), updatedAt: row.updatedAt };
}

@Injectable()
export class ContentSiteService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  async site(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const row = await siteOf(this.db, projectId);
    if (!row) return emptySite;
    return siteView(row);
  }

  // Fields left out keep their value. An empty address clears it. IndexNow needs the address, and its key is
  // made once and kept, so the file on the site stays valid when IndexNow is turned off and on again.
  async save(tenant: string, projectId: string, input: ContentSiteDto) {
    const project = await this.research.project(tenant, projectId);
    return this.db.transaction(async tx => {
      await tx.insert(contentSites).values({ projectId }).onConflictDoNothing();
      const [current] = await tx.select().from(contentSites).where(eq(contentSites.projectId, projectId)).for('update');
      const next = { ...current! };
      if (input.articleAddress === null) next.articleAddress = null;
      if (typeof input.articleAddress === 'string') next.articleAddress = checkedAddress(input.articleAddress, project.domain);
      if (input.indexNow !== undefined) next.indexNow = input.indexNow;
      const indexingWithoutAddress = next.indexNow && !next.articleAddress;
      if (indexingWithoutAddress) {
        throw new BadRequestException('IndexNow needs the article address. Set the address first, or turn IndexNow off.');
      }
      if (next.indexNow && !next.indexNowKey) next.indexNowKey = newIndexNowKey();
      const [saved] = await tx.update(contentSites).set({ articleAddress: next.articleAddress, indexNow: next.indexNow,
        indexNowKey: next.indexNowKey, updatedAt: new Date() }).where(eq(contentSites.projectId, projectId)).returning();
      return siteView(saved!);
    });
  }

  // Reads the key file the way a search engine would, so the person knows before the first article goes out.
  async checkKey(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    const row = await siteOf(this.db, projectId);
    if (!row) throw new ConflictException(noKeyMessage);
    const keyLocation = keyLocationOf(row);
    if (!keyLocation) throw new ConflictException(noKeyMessage);
    const check = await checkIndexNowKey(keyLocation, row.indexNowKey!, project.domain);
    return { keyLocation, ...check };
  }
}
