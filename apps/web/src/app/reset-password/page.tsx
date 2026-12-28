import { ResetPassword } from '../../components/reset-password';

export default async function ResetPasswordPage({
  searchParams
}: {
  searchParams: Promise<{ token?: string | string[]; error?: string | string[] }>;
}) {
  const query = await searchParams;
  const token = typeof query.token === 'string' && !query.error ? query.token : '';
  return <ResetPassword token={token} />;
}
