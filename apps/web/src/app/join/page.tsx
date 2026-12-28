import { cookies } from 'next/headers';
import { callApi } from '../../lib/api-server';
import { browserCredential, signInMethods } from '../../lib/browser-auth';
import { Login } from '../../components/login';
import { InvitationKeeper, JoinInvitation } from '../../components/join-invitation';

export const dynamic = 'force-dynamic';

// Only an account can join a workspace, so a workspace access key gets the account sign-in first.
export default async function JoinPage() {
  const credential = browserCredential(await cookies());
  const account = credential !== null && typeof credential !== 'string';
  let signedIn = false;
  if (account) signedIn = Boolean((await callApi('auth/session', credential).catch(() => null))?.ok);
  if (signedIn) return <JoinInvitation />;
  return (
    <InvitationKeeper>
      <Login methods={await signInMethods()} />
    </InvitationKeeper>
  );
}
