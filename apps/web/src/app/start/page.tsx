import { cookies } from 'next/headers';
import { browserCredential, workspaceMember } from '../../lib/browser-auth';
import { legalPages } from '../../lib/legal-pages';
import { StartWorkspace } from '../../components/start-workspace';

export const dynamic = 'force-dynamic';

export default async function StartPage() {
  const credential = browserCredential(await cookies());
  const member = credential && (await workspaceMember(credential));
  return <StartWorkspace signedIn={Boolean(member)} legal={legalPages()} />;
}
