import type { CheerioAPI } from 'cheerio';

const blockElements = 'address, article, aside, blockquote, caption, dd, div, dl, dt, figcaption, figure, footer, '
  + 'form, h1, h2, h3, h4, h5, h6, header, hr, li, main, nav, ol, p, pre, section, table, tbody, td, tfoot, th, '
  + 'thead, tr, ul';

// Ends each block element with a line break, so the text of two neighbouring blocks never runs together, as it does
// on a page with no whitespace between its tags.
export function separateBlocks(page: CheerioAPI) {
  page('br').replaceWith('\n');
  page(blockElements).append('\n');
}

// The lines of a text with their spaces made single, without the empty ones.
export function textLines(text: string) {
  return text.split('\n').map(line => line.replace(/\s+/g, ' ').trim()).filter(Boolean);
}
