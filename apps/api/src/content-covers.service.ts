import { BadRequestException, Inject, Injectable, ServiceUnavailableException } from '@nestjs/common';
import { OpenImageError, openImage, searchOpenImages, type OpenImage } from '@ever-pinler/providers';
import { ContentArticlesService } from './content-articles.service.js';
import type { ArticleCoverDto } from './dto.js';
import type { ArticleCover } from './schema.js';

const searchLength = 200;

function imageFailure(error: unknown) {
  if (!(error instanceof OpenImageError)) return error;
  if (error.unavailable) return new ServiceUnavailableException(error.message);
  return new BadRequestException(error.message);
}

@Injectable()
export class ContentCoversService {
  constructor(@Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}

  // Without words of its own, the search uses the article's query, then its title.
  async options(tenant: string, projectId: string, articleId: string, words: string | undefined) {
    const article = await this.articles.read(tenant, projectId, articleId);
    let query = words?.trim() ?? '';
    if (query.length > searchLength) {
      throw new BadRequestException('Search with ' + searchLength + ' characters at most.');
    }
    if (!query) query = article.headline.keyword ?? '';
    if (!query) query = article.title;
    try {
      return { query, images: await searchOpenImages(query) };
    } catch (error) {
      throw imageFailure(error);
    }
  }

  // The licence and credit are read from the file page here, never taken from the request.
  async set(tenant: string, projectId: string, articleId: string, input: ArticleCoverDto) {
    await this.articles.read(tenant, projectId, articleId);
    let found: OpenImage;
    try {
      found = await openImage(input.page);
    } catch (error) {
      throw imageFailure(error);
    }
    const { description: _description, ...image } = found;
    const cover: ArticleCover = { ...image, alt: input.alt };
    return this.articles.changeCover(tenant, projectId, articleId, input.revision, cover, input.origin ?? 'manual');
  }

  remove(tenant: string, projectId: string, articleId: string, revision: number) {
    return this.articles.changeCover(tenant, projectId, articleId, revision, null, 'manual');
  }
}
