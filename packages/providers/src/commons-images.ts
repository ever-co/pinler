import { userAgent } from './outbound.js';
import { num, obj, rows, str, type Row } from './vendor-utils.js';

export const commonsApi = 'https://commons.wikimedia.org/w/api.php';
const commonsHost = 'commons.wikimedia.org';
const filePath = '/wiki/File:';
// Wikimedia asks automated clients to say who they are and where to find them.
export const commonsAgent = userAgent + ' (https://github.com/ever-co/pinler)';
const coverWidth = 1200;
const narrowestCover = 600;
const searchedFiles = 50;
const shownImages = 24;
const requestTimeout = 20_000;
const coverTypes = new Set(['image/jpeg', 'image/png', 'image/webp']);
const metadataFields = 'LicenseShortName|LicenseUrl|Artist|AttributionRequired|ImageDescription';
const creatorLength = 200;
const descriptionLength = 300;

export interface OpenImage {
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

export interface OpenImageOptions {
  signal?: AbortSignal;
}

// Unavailable when Commons could not be reached; otherwise the file itself was refused.
export class OpenImageError extends Error {
  constructor(message: string, readonly unavailable = false) {
    super(message);
    this.name = 'OpenImageError';
  }
}

// Licences that let a commercial site show the image, resized, with a credit: public domain, CC0, CC BY and CC BY-SA.
export function openLicense(shortName: string) {
  const name = shortName.trim().toLowerCase();
  const publicDomain = ['public domain', 'cc0'].includes(name) || name.startsWith('cc0 ');
  if (publicDomain) return true;
  return /^cc by(-sa)? [\d.,]+( [a-z]{2,3})?$/.test(name);
}

const entities: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'", nbsp: ' ' };

// Commons gives the author and description as HTML. A credit line needs the text only.
export function plainText(html: string, limit: number) {
  const tagless = html.replace(/<[^>]*>/g, ' ');
  const decoded = tagless.replace(/&(amp|lt|gt|quot|#39|nbsp);/g, (_, name: string) => entities[name] ?? '');
  const text = decoded.replace(/\s+/g, ' ').trim();
  if (!text) return null;
  return text.slice(0, limit);
}

// The thumbnail address without the tracking parameters Commons appends.
function imageAddress(value: string) {
  const address = URL.parse(value);
  if (!address) return null;
  if (address.protocol !== 'https:') return null;
  for (const name of [...address.searchParams.keys()]) {
    if (name.startsWith('utm_')) address.searchParams.delete(name);
  }
  return address.href;
}

function creditOf(creator: string | null, license: string) {
  if (!creator) return 'Photo via Wikimedia Commons, ' + license;
  return 'Photo: ' + creator + ', ' + license + ', via Wikimedia Commons';
}

function metadataValue(metadata: Row, field: string) {
  return str(obj(metadata[field]).value);
}

function imageOf(page: Row): OpenImage | null {
  const [info] = rows(page.imageinfo);
  if (!info) return null;
  const metadata = obj(info.extmetadata);
  const license = metadataValue(metadata, 'LicenseShortName').trim();
  if (!openLicense(license)) return null;
  if (!coverTypes.has(str(info.mime))) return null;
  const width = num(info.thumbwidth);
  const height = num(info.thumbheight);
  const url = imageAddress(str(info.thumburl));
  const pageUrl = str(info.descriptionurl);
  if (width === null) return null;
  if (height === null) return null;
  if ((num(info.width) ?? 0) < narrowestCover) return null;
  if (!url) return null;
  if (!pageUrl.startsWith('https://' + commonsHost + filePath)) return null;
  const creator = plainText(metadataValue(metadata, 'Artist'), creatorLength);
  const licenseUrl = metadataValue(metadata, 'LicenseUrl') || null;
  return {
    source: 'commons', url, width, height, page: pageUrl,
    title: str(page.title).replace(/^File:/, ''),
    description: plainText(metadataValue(metadata, 'ImageDescription'), descriptionLength),
    license, licenseUrl, creator,
    attributionRequired: metadataValue(metadata, 'AttributionRequired') !== 'false',
    credit: creditOf(creator, license),
  };
}

function withTimeout(signal: AbortSignal | undefined) {
  const timeout = AbortSignal.timeout(requestTimeout);
  if (!signal) return timeout;
  return AbortSignal.any([signal, timeout]);
}

async function askCommons(parameters: Record<string, string>, options: OpenImageOptions) {
  const address = new URL(commonsApi);
  const common = { action: 'query', format: 'json', formatversion: '2', prop: 'imageinfo',
    iiprop: 'url|size|mime|extmetadata', iiurlwidth: String(coverWidth), iiextmetadatafilter: metadataFields };
  for (const [name, value] of Object.entries({ ...common, ...parameters })) address.searchParams.set(name, value);
  const signal = withTimeout(options.signal);
  let response: Response;
  try {
    response = await fetch(address, { headers: { 'user-agent': commonsAgent, accept: 'application/json' },
      redirect: 'error', signal });
  } catch {
    throw new OpenImageError('Wikimedia Commons did not answer. Try again in a minute.', true);
  }
  if (!response.ok) {
    throw new OpenImageError('Wikimedia Commons answered HTTP ' + response.status + '. Try again later.', true);
  }
  const answer = obj(await response.json());
  return rows(obj(answer.query).pages);
}

// Openly licensed photos for the words, in Commons' search order, that can serve as a cover.
export async function searchOpenImages(words: string, options: OpenImageOptions = {}) {
  const query = words.trim();
  if (!query) return [];
  const pages = await askCommons({ generator: 'search', gsrsearch: query + ' filetype:bitmap', gsrnamespace: '6',
    gsrlimit: String(searchedFiles) }, options);
  const ordered = [...pages].sort((a, b) => (num(a.index) ?? 0) - (num(b.index) ?? 0));
  const images = ordered.map(imageOf).filter(image => image !== null);
  return images.slice(0, shownImages);
}

function fileTitle(page: string) {
  const address = URL.parse(page);
  if (!address) return null;
  const onCommons = address.protocol === 'https:' && address.hostname === commonsHost;
  if (!onCommons || !address.pathname.startsWith(filePath)) return null;
  return decodeURIComponent(address.pathname.slice('/wiki/'.length)).replaceAll('_', ' ');
}

// Reads one file again from its Commons page, so the licence comes from Commons and never from the caller.
export async function openImage(page: string, options: OpenImageOptions = {}) {
  const title = fileTitle(page);
  if (!title) throw new OpenImageError('Give the address of a file page on Wikimedia Commons.');
  const [found] = await askCommons({ titles: title }, options);
  if (!found || found.missing) throw new OpenImageError('This file is not on Wikimedia Commons.');
  const image = imageOf(found);
  if (!image) {
    throw new OpenImageError('This file cannot be a cover: it needs a public domain, CC0, CC BY or CC BY-SA licence, '
      + 'a JPEG, PNG or WebP format and a width of at least 600 pixels.');
  }
  return image;
}
