import { AccountWorkspace } from '../../../components/account-workspace';

export const dynamic = 'force-dynamic';

export default async function AccountSignInPage({
  searchParams
}: {
  searchParams: Promise<Record<string, string | string[] | undefined>>;
}) {
  const { error } = await searchParams;
  return <AccountWorkspace view="sign-in" linkFailed={Boolean(error)} />;
}
