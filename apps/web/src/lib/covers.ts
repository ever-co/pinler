export interface CoverImage {
  source: 'commons';
  url: string;
  width: number;
  height: number;
  page: string;
  title: string;
  description: string | null;
  license: string;
  licenseUrl: string | null;
  creator: string | null;
  attributionRequired: boolean;
  credit: string;
}
export interface ArticleCover extends Omit<CoverImage, 'description'> {
  alt: string;
}
export interface CoverOptions {
  query: string;
  images: CoverImage[];
}

export const altMaxLength = 300;

export function coverOptionsPath(projectId: string, articleId: string, words: string) {
  const path = 'projects/' + projectId + '/content/articles/' + articleId + '/cover-options';
  const query = words.trim();
  if (!query) return path;
  return path + '?q=' + encodeURIComponent(query);
}

export function coverSearchLabel(searching: boolean, hasCover: boolean) {
  if (searching) return 'Close the search';
  if (hasCover) return 'Change the cover';
  return 'Find a cover';
}

export function creditLine(image: Pick<CoverImage, 'credit' | 'attributionRequired'>) {
  if (image.attributionRequired) return image.credit + '. The licence asks sites to show this credit.';
  return image.credit + '. No credit required.';
}

// The file's own description is a starting point for the alt text, cut at a word to fit.
export function altFrom(image: Pick<CoverImage, 'description'>) {
  const text = (image.description ?? '').replace(/\s+/g, ' ').trim();
  if (text.length <= altMaxLength) return text;
  const cut = text.slice(0, altMaxLength);
  const lastSpace = cut.lastIndexOf(' ');
  if (lastSpace <= 0) return cut;
  return cut.slice(0, lastSpace);
}
