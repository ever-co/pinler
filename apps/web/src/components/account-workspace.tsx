import { cookies } from 'next/headers';
import { redirect } from 'next/navigation';
import { browserCredential, signInMethods, workspaceMember } from '../lib/browser-auth';
import { Login } from './login';
import { Workspace } from './workspace';

export async function AccountWorkspace({
  view,
  linkFailed = false
}: {
  view: 'sign-in' | 'integration-keys' | 'team';
  linkFailed?: boolean;
}) {
  const credential = browserCredential(await cookies());
  if (typeof credential === 'string') redirect('/');
  const [methods, member] = await Promise.all([signInMethods(), credential && workspaceMember(credential)]);
  // A visitor signs in or signs up here, and the work they started moves into that account.
  if (!member || member.visitor) return <Login methods={methods} />;
  if (view !== 'sign-in') return <Workspace path={[]} accountSignedIn accountSettings={{ view }} />;
  const settings = { view, methods, linkFailed } as const;
  return <Workspace path={[]} accountSignedIn accountSettings={settings} />;
}
