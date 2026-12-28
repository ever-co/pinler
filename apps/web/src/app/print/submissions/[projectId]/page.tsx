import type { Metadata } from 'next';
import { cookies } from 'next/headers';
import { hasSession, signInMethods } from '../../../../lib/browser-auth';
import { Login } from '../../../../components/login';
import { PrintableSubmissionReport } from '../../../../components/submission-report';

export const dynamic = 'force-dynamic';
export const metadata: Metadata = {
  title: 'Submissions report',
  robots: { index: false, follow: false },
};

export default async function Page({ params }: { params: Promise<{ projectId: string }> }) {
  if (!(await hasSession(await cookies()))) return <Login methods={await signInMethods()} />;
  return <PrintableSubmissionReport projectId={(await params).projectId} />;
}
