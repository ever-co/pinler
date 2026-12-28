import type { Metadata } from 'next';
import { SharedSubmissionReportPage } from '../../../../components/submission-report';

export const dynamic = 'force-dynamic';
export const metadata: Metadata = {
  title: 'Shared submissions report',
  referrer: 'no-referrer',
  robots: { index: false, follow: false },
};

export default async function Page({ params }: { params: Promise<{ projectId: string }> }) {
  return <SharedSubmissionReportPage projectId={(await params).projectId} />;
}
