import { cache } from 'react';
import type { Metadata } from 'next';
import { notFound } from 'next/navigation';
import { ListedPage } from '../../../components/listed-page';
import { readPublicApi } from '../../../lib/api-server';
import { isListingBadgeId, type ListingBadgeEvidence } from '../../../lib/submissions';

export const dynamic = 'force-dynamic';

const pageSize = 200;

async function readPage(badgeId: string, offset: number) {
  const response = await readPublicApi('shared/listing-badges/' + badgeId + '?limit=' + pageSize + '&offset=' + offset);
  if (response.status === 404) notFound();
  if (!response.ok) throw new Error('The listings could not be read. Try again in a minute.');
  return (await response.json()) as ListingBadgeEvidence;
}

// The title and the page read the same answer once per visit.
const readEvidence = cache(async (badgeId: string) => {
  if (!isListingBadgeId(badgeId)) notFound();
  const evidence = await readPage(badgeId, 0);
  let last = evidence.entries;
  while (last.length === pageSize) {
    const next = await readPage(badgeId, evidence.entries.length);
    last = next.entries;
    evidence.entries.push(...last);
  }
  return evidence;
});

type Props = { params: Promise<{ badgeId: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { product } = await readEvidence((await params).badgeId);
  return { title: 'Where ' + product.name + ' is listed', description: product.summary, robots: { index: false, follow: false } };
}

export default async function Page({ params }: Props) {
  return <ListedPage evidence={await readEvidence((await params).badgeId)} />;
}
