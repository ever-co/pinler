import type { WriterMessage } from '@ever-pinler/providers';
import { UnreadableReply } from './article-prompt.js';

export interface SummaryBrief {
  destination: { name: string; kind: string; topics: string[]; checklist: string[] };
  product: { name: string; kind: string; summary: string; description: string; categories: string[]; license: string | null;
    pricing: string; openSource: boolean };
  maxLength: number;
}

// Every object sets additionalProperties to false, as structured output requires.
export const summarySchema = {
  type: 'object',
  properties: {
    summary: { type: 'string', description: 'The summary the destination shows, one line of plain text.' },
  },
  required: ['summary'],
  additionalProperties: false,
};

function rulesFor(brief: SummaryBrief) {
  const lines = [
    'Write at most ' + brief.maxLength + ' characters, on one line, in plain text without Markdown or links.',
    'Leave out the product name: the destination shows it next to the summary.',
    'Say what the product does and for whom. No superlatives, prices or calls to action.',
    'Use only what the product profile says. Never invent customers, numbers, awards or results.',
  ];
  for (const item of brief.destination.checklist) lines.push('The destination asks: ' + item);
  return lines;
}

function productLines(brief: SummaryBrief) {
  const { product } = brief;
  const lines = ['Name: ' + product.name, 'Kind: ' + product.kind, 'Summary: ' + product.summary,
    'Description: ' + product.description, 'Pricing: ' + product.pricing];
  if (product.categories.length) lines.push('Categories: ' + product.categories.join(', '));
  if (product.license) lines.push('License: ' + product.license);
  if (product.openSource) lines.push('Open source: yes');
  return lines;
}

export function summaryPrompt(brief: SummaryBrief): WriterMessage[] {
  const { destination } = brief;
  const system = 'You write the summary ' + destination.name + ', a ' + destination.kind + ' about '
    + destination.topics.join(', ') + ', shows for a product. Answer with one JSON object holding the summary.\n\n'
    + rulesFor(brief).map(line => '- ' + line).join('\n');
  return [{ role: 'system', content: system }, { role: 'user', content: productLines(brief).join('\n') }];
}

export function summaryFromReply(reply: string, maxLength: number) {
  let value: unknown;
  try {
    value = JSON.parse(reply);
  } catch {
    throw new UnreadableReply('The model answered with something other than a summary. Try again.');
  }
  const written = (value ?? {}) as Record<string, unknown>;
  let summary = '';
  if (typeof written.summary === 'string') summary = written.summary.replace(/\s*[\r\n]+\s*/g, ' ').trim();
  if (!summary) throw new UnreadableReply('The model returned an empty summary. Try again.');
  if (summary.length > maxLength) {
    throw new UnreadableReply('The model wrote ' + summary.length + ' characters and this destination takes up to ' + maxLength
      + '. Ask again or write it yourself.');
  }
  return summary;
}
