const label = 'listed on';
const height = 20;
const padding = 6;
// How wide Verdana draws each character the badge uses, in pixels at 11px. textLength holds each word to that width in
// every renderer, so a reader without the font sees the same badge.
const digitWidth = 7;
const characterWidths: Record<string, number> = { ' ': 3.9, d: 6.9, e: 6.6, i: 3, l: 3, n: 7, o: 6.7, s: 5.7, t: 4.3, y: 6.5 };
const labelColor = '#555555';
const valueColor = '#2453c7';

export function listingBadgeValue(count: number) {
  if (count === 0) return 'no sites yet';
  if (count === 1) return '1 site';
  return count + ' sites';
}

function badgeTitle(count: number) {
  if (count === 0) return 'Not listed on any site yet';
  return 'Listed on ' + listingBadgeValue(count);
}

function textWidth(text: string) {
  const widths = [...text].map(character => characterWidths[character] ?? digitWidth);
  return Math.round(widths.reduce((total, width) => total + width, 0));
}

function word(text: string, left: number) {
  const width = textWidth(text);
  const middle = left + padding + width / 2;
  return '<text x="' + middle + '" y="14" textLength="' + width + '">' + text + '</text>';
}

// Drawn from the count alone, so no text from the workspace ever reaches the image.
export function listingBadgeImage(count: number) {
  const value = listingBadgeValue(count);
  const labelWidth = textWidth(label) + padding * 2;
  const valueWidth = textWidth(value) + padding * 2;
  const width = labelWidth + valueWidth;
  const title = badgeTitle(count);
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" width="' + width + '" height="' + height + '" role="img" aria-label="' + title + '">',
    '<title>' + title + '</title>',
    '<rect width="' + labelWidth + '" height="' + height + '" fill="' + labelColor + '"/>',
    '<rect x="' + labelWidth + '" width="' + valueWidth + '" height="' + height + '" fill="' + valueColor + '"/>',
    '<g fill="#ffffff" font-family="Verdana,Geneva,DejaVu Sans,sans-serif" font-size="11" text-anchor="middle">',
    word(label, 0),
    word(value, labelWidth),
    '</g>',
    '</svg>',
  ].join('');
}
