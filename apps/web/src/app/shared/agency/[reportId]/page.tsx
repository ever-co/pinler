import type { Metadata } from 'next';
import { SharedAgencyReport } from '../../../../components/agency-summary';

export const dynamic = 'force-dynamic';
export const metadata: Metadata = {
  title: 'Shared agency report',
  referrer: 'no-referrer',
  robots: { index: false, follow: false },
};
export default async function Page({ params }: { params: Promise<{ reportId: string }> }) {
  return <SharedAgencyReport reportId={(await params).reportId} />;
}
