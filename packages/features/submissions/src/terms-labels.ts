// SPDX-License-Identifier: Apache-2.0
/** What a destination asks and what it gives back, in the words of the entry page. */
import type { DestinationTerms } from '@ever-pinler/runtime-api-client/api';
import { planLine } from './price.ts';
import { text } from './texts/texts.ts';

type LinkKind = NonNullable<DestinationTerms['linkKind']>;

export interface TermLine {
  label: string;
  lines: string[];
}

const accounts: Record<string, string> = { google: 'Google', github: 'GitHub', x: 'X', linkedin: 'LinkedIn' };

function accountName(provider: string) {
  if (provider === 'email') return text('termsEmail');
  return accounts[provider] ?? provider;
}

function signInLines(signIn: DestinationTerms['signIn']) {
  if (!signIn) return [];
  if (!signIn.required) return [text('termsNoSignIn')];
  if (!signIn.providers.length) return [text('termsSignIn')];
  const names = signIn.providers.map(accountName);
  return [text('termsSignInWith', { accounts: names.reduce((first, second) => text('termsOr', { first, second })) })];
}

function backlinkLines(backlink: DestinationTerms['backlink']) {
  if (!backlink) return [];
  if (backlink.required === 'no') return [text('termsBacklink.no')];
  const what = text(`termsBacklinkKind.${backlink.kind ?? 'either'}`);
  const where = text(`termsBacklinkPlace.${backlink.where ?? 'any-page'}`);
  const asked = text(`termsBacklink.${backlink.required}`, { what, where });
  const days = backlink.checkAfterDays;
  return days ? [asked, text('termsBacklinkCheck', { count: days })] : [asked];
}

const linkLines = (kind: LinkKind | null) => (kind ? [text(`termsLink.${kind}`)] : []);

function launchLines(launch: DestinationTerms['launch']) {
  if (!launch) return [];
  const day = text(`termsLaunch.${launch.kind}`);
  if (launch.cohort !== 'day' && launch.cohort !== 'week') return [day];
  return [day, text(`termsCohort.${launch.cohort}`)];
}

function formLines({ formHost, botCheck }: DestinationTerms) {
  const lines = formHost ? [text('termsFormHost', { host: formHost })] : [];
  return botCheck ? [...lines, text('termsBotCheck')] : lines;
}

/** The facts the destination's own pages give, one label each. A fact nobody read has no line. */
export function termLines(terms: DestinationTerms): TermLine[] {
  const all: TermLine[] = [
    { label: text('termsCost'), lines: terms.plans.map(planLine) },
    { label: text('termsOperator'), lines: terms.operator ? [terms.operator] : [] },
    { label: text('termsFirst'), lines: terms.steps.map(({ kind, count }) => text(`termsStep.${kind}`, { count })) },
    { label: text('termsAccount'), lines: signInLines(terms.signIn) },
    { label: text('termsForm'), lines: formLines(terms) },
    { label: text('termsLinkBack'), lines: backlinkLines(terms.backlink) },
    { label: text('termsYourLink'), lines: linkLines(terms.linkKind) },
    { label: text('termsLaunchDay'), lines: launchLines(terms.launch) },
  ];
  return all.filter(({ lines }) => lines.length > 0);
}
