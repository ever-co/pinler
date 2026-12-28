import { cookies } from 'next/headers';
import { notFound } from 'next/navigation';
import { browserCredential, signInMethods, startOffered, workspaceMember } from '../../lib/browser-auth';
import { Login } from '../../components/login';
import { Workspace } from '../../components/workspace';
import type { DemoSession } from '../../components/demo-notice';
import { demoRoleOf, demoSignUpUrl, readDemo } from '../../lib/demo.mjs';

export const dynamic = 'force-dynamic';
const projectSections = new Set([
  'agency-reports',
  'overview', 'research', 'runs', 'schedules', 'alerts', 'briefs', 'providers',
  'watchlist', 'actions', 'si', 'answer-cohorts', 'audit-history', 'reports', 'saved-views', 'submissions', 'content',
  'mentions', 'press',
]);
export default async function Page({ params }: { params: Promise<{ path?: string[] }> }) {
  const { path = [] } = await params;
  if (
    path.length &&
    !(path.length === 1 && path[0] === 'providers') &&
    (path[0] !== 'projects' ||
      path.length > 4 ||
      !path[1] ||
      !/^[\w-]+$/.test(path[1]) ||
      (path[2] && !projectSections.has(path[2])) ||
      (path[3] && (path[2] !== 'runs' || !/^[\w-]+$/.test(path[3]))))
  )
    notFound();
  const credential = browserCredential(await cookies());
  const member = credential && (await workspaceMember(credential));
  const demo = await readDemo();
  if (!credential || !member) {
    // Someone who follows a link to a project needs the account that holds it, so only the front door offers a start.
    const mayStart = path.length === 0 && !demo && (await startOffered());
    return <Login methods={await signInMethods()} demo={demo} mayStart={mayStart} />;
  }
  const accountSignedIn = typeof credential !== 'string' && !member.visitor;
  const demoRole = demoRoleOf(credential, demo);
  let demoSession: DemoSession | undefined;
  if (demo && demoRole) demoSession = { role: demoRole.label, resetHours: demo.resetHours, signUpUrl: demoSignUpUrl() };
  return <Workspace path={path} accountSignedIn={accountSignedIn} visitor={member.visitor} demo={demoSession} />;
}
