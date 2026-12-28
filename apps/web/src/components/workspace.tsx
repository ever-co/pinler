'use client';
import { useRef, useState } from 'react';
import { useRouter } from 'next/navigation';
import Link from 'next/link';
import { QueryClient, QueryClientProvider, useQuery } from '@tanstack/react-query';
import {
  BookOpen,
  Bell,
  CalendarClock,
  Files,
  ChevronRight,
  CirclePlus,
  BookmarkCheck,
  Clock3,
  ClipboardList,
  Bookmark,
  Layers3,
  LayoutDashboard,
  Columns2,
  LogOut,
  Plug,
  KeyRound,
  Cable,
  Megaphone,
  MessageSquare,
  MessageSquareQuote,
  PenLine,
  Search,
  Send,
  Users
} from 'lucide-react';
import { collectPages, request } from '../lib/client';
import type { Project } from '../lib/models';
import { NewProject } from './projects';
import { AuditHistory } from './audit-history';
import { Alerts } from './alerts';
import { SavedViews } from './saved-views';
import { ErrorMessage, Empty } from './shared';
import { Overview, History, Providers, Schedules, Briefs, Result } from './reports';
import { Watchlist, Actions } from './planning';
import { AssistantPanel, type ChatMode } from './assistant-panel';
import { Research } from './research';
import { ProductLogo } from './product-logo';
import { SourceDownload } from './source-download';
import { ProjectReports } from './project-reports';
import { AgencyReports } from './agency-reports';
import { AnswerCohorts } from './answer-cohorts';
import { PressReleases } from './press-releases';
import { Submissions } from './submissions';
import { Content } from './content';
import { Mentions } from './mentions';
import { SignInSettings, type SignInSettingsProps } from './sign-in-settings';
import { IntegrationKeys } from './integration-keys';
import { VisitorBanner } from './visitor-banner';
import { WorkspaceSwitcher } from './workspace-switcher';
import { Team } from './team';
import { DemoNotice, type DemoSession } from './demo-notice';
import accountStyles from './sign-in-settings.module.css';

const navigation = [
  { id: 'overview', label: 'Overview', icon: LayoutDashboard },
  { id: 'research', label: 'New research', icon: Search },
  { id: 'runs', label: 'Run history', icon: Clock3 },
  { id: 'answer-cohorts', label: 'Answer comparisons', icon: Columns2 },
  { id: 'mentions', label: 'Mentions', icon: MessageSquareQuote },
  { id: 'schedules', label: 'Schedules', icon: CalendarClock },
  { id: 'alerts', label: 'Alerts', icon: Bell },
  { id: 'watchlist', label: 'Watchlist', icon: Bookmark },
  { id: 'audit-history', label: 'Audit history', icon: Files },
  { id: 'actions', label: 'Action plan', icon: ClipboardList },
  { id: 'briefs', label: 'Briefs', icon: BookOpen },
  { id: 'reports', label: 'Reports', icon: Layers3 },
  { id: 'content', label: 'Content', icon: PenLine },
  { id: 'submissions', label: 'Submissions', icon: Send },
  { id: 'press', label: 'Press', icon: Megaphone },
  { id: 'saved-views', label: 'Saved views', icon: BookmarkCheck },
  { id: 'providers', label: 'Providers', icon: Plug }
];
type AccountSettings = ({ view: 'sign-in' } & SignInSettingsProps) | { view: 'integration-keys' } | { view: 'team' };
const accountTitles = { 'sign-in': 'Sign-in methods', 'integration-keys': 'Integration keys', team: 'Team' };
type WorkspaceProps = {
  path: string[];
  accountSignedIn?: boolean;
  accountSettings?: AccountSettings;
  visitor?: { expiresAt: string };
  demo?: DemoSession;
};

export function Workspace(props: WorkspaceProps) {
  const [client] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: { retry: false, staleTime: 15_000, refetchOnWindowFocus: false },
          mutations: { retry: false }
        }
      })
  );
  return (
    <QueryClientProvider client={client}>
      <Shell {...props} />
    </QueryClientProvider>
  );
}
function Shell({ path, accountSignedIn, accountSettings, visitor, demo }: WorkspaceProps) {
  const router = useRouter();
  const [chatMode, setChatMode] = useState<ChatMode>('closed');
  const launcher = useRef<HTMLButtonElement>(null);
  const [error, setError] = useState<unknown>(null);
  const projects = useQuery({
    queryKey: ['projects'],
    queryFn: ({ signal }) => collectPages<Project>('projects', signal)
  });
  const globalSettings = path.length === 1 && path[0] === 'providers';
  const requested = path[1];
  const selectedProject = requested ? projects.data?.find((p) => p.id === requested) : projects.data?.[0];
  const project = accountSettings ? undefined : selectedProject;
  const creating =
    !accountSettings && !globalSettings &&
    (requested === 'new' || (!requested && projects.isSuccess && projects.data.length === 0));
  const section = globalSettings ? 'providers' : (path[2] ?? 'overview');
  const base = project ? '/projects/' + encodeURIComponent(project.id) : '';
  const selectedChatMode =
    project && !creating && !globalSettings
      ? section === 'si' && chatMode === 'closed'
        ? 'left'
        : chatMode
      : 'closed';
  function changeChatMode(mode: ChatMode) {
    setChatMode(mode);
    if (mode === 'closed') {
      if (section === 'si') router.replace(base + '/overview');
      requestAnimationFrame(() => launcher.current?.focus());
    }
  }
  const title = accountSettings ? accountTitles[accountSettings.view] : creating
    ? 'Create project'
    : path[3]
      ? 'Run evidence'
        : (section === 'agency-reports' ? 'Agency reports' : navigation.find((n) => n.id === section)?.label ?? 'Overview');
  async function logout() {
    try {
      const result = await request<{ url?: string }>('/api/session', 'DELETE');
      location.assign(result.url || '/');
    } catch (cause) {
      setError(cause);
    }
  }
  return (
    <div className={'app-shell chat-' + selectedChatMode}>
      <a href="#content" className="skip">
        Skip to content
      </a>
      <aside className="sidebar">
        <Link href="/" className="wordmark">
          <ProductLogo />
        </Link>
        <div className="project-control">
          {accountSignedIn && <WorkspaceSwitcher />}
          <label htmlFor="project">Project</label>
          <select
            id="project"
            value={project?.id ?? ''}
            onChange={(e) => router.push('/projects/' + encodeURIComponent(e.target.value) + '/overview')}
          >
            <option value="" disabled>
              Select project
            </option>
            {projects.data?.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <Link href="/projects/new" className="new-project">
            <CirclePlus aria-hidden="true" />
            New project
          </Link>
        </div>
        {project && (
          <nav aria-label="Project navigation">
            <button
              ref={launcher}
              className="assistant-entry"
              type="button"
              aria-expanded={selectedChatMode !== 'closed'}
              aria-controls="ever-si-panel"
              onClick={() => changeChatMode(selectedChatMode === 'closed' ? 'left' : 'closed')}
            >
              <MessageSquare aria-hidden="true" />
              Ever SI
            </button>
            <label className="mobile-section">
              View
              <select
                value={section === 'si' ? 'overview' : section}
                onChange={(e) => router.push(base + '/' + e.target.value)}
              >
                {navigation.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.label}
                  </option>
                ))}
              </select>
            </label>
            {navigation.map((item) => (
              <Link key={item.id} aria-current={section === item.id ? 'page' : undefined} href={base + '/' + item.id}>
                <item.icon aria-hidden="true" />
                {item.label}
              </Link>
            ))}
          </nav>
        )}
        {(!project || accountSignedIn) && (
          <div className={accountStyles.accountLinks}>
            {!project && (
              <Link href="/providers" className={accountStyles.accountLink} aria-current={globalSettings ? 'page' : undefined}>
                <Plug aria-hidden="true" /> Workspace providers
              </Link>
            )}
            {accountSignedIn && (
              <Link href="/account/sign-in" className={accountStyles.accountLink} aria-current={accountSettings?.view === 'sign-in' ? 'page' : undefined}>
                <KeyRound aria-hidden="true" /> Sign-in methods
              </Link>
            )}
            {accountSignedIn && (
              <Link href="/account/integration-keys" className={accountStyles.accountLink} aria-current={accountSettings?.view === 'integration-keys' ? 'page' : undefined}>
                <Cable aria-hidden="true" /> Integration keys
              </Link>
            )}
            {accountSignedIn && (
              <Link href="/account/team" className={accountStyles.accountLink} aria-current={accountSettings?.view === 'team' ? 'page' : undefined}>
                <Users aria-hidden="true" /> Team
              </Link>
            )}
          </div>
        )}
        {!visitor && (
          <button className="quiet sign-out" onClick={logout}>
            <LogOut aria-hidden="true" />
            Disconnect
          </button>
        )}
      </aside>
      {project && (
        <AssistantPanel
          key={project.id}
          projectId={project.id}
          mode={selectedChatMode}
          onMode={changeChatMode}
          onFollow={() => setChatMode('closed')}
          visitor={Boolean(visitor)}
        />
      )}
      <main id="content" className="content">
        {visitor && <VisitorBanner expiresAt={visitor.expiresAt} />}
        {demo && <DemoNotice {...demo} onSwitch={logout} />}
        <div className="crumb">
          <Layers3 aria-hidden="true" />
          <Link href="/">Workspace</Link>
          {accountSettings && (
            <>
              <ChevronRight aria-hidden="true" /><span>Account</span>
            </>
          )}
          {project && (
            <>
              <ChevronRight aria-hidden="true" />
              <Link href={base + '/overview'}>{project.name}</Link>
            </>
          )}
          <SourceDownload />
        </div>
        <header className="page-heading">
          <div>
            <h1>{title}</h1>
            {project && (
              <p>
                {project.domain} <span aria-hidden="true">·</span> {project.market} <span aria-hidden="true">·</span>{' '}
                {project.language}
              </p>
            )}
          </div>
          {project && section !== 'research' && (
            <Link href={base + '/research'} className="primary button-link">
              <Search aria-hidden="true" />
              New research
            </Link>
          )}
        </header>
        <ErrorMessage error={projects.error || error} />
        {accountSettings?.view === 'team' ? (
          <Team />
        ) : accountSettings?.view === 'integration-keys' ? (
          <IntegrationKeys onSignOut={logout} />
        ) : accountSettings?.view === 'sign-in' ? (
          <SignInSettings {...accountSettings} onSignOut={logout} />
        ) : projects.isPending ? (
          <p className="muted" role="status">
            Loading projects…
          </p>
        ) : globalSettings ? (
          <Providers />
        ) : creating ? (
          <NewProject />
        ) : !project ? (
          projects.isSuccess && (
            <Empty title="Project unavailable">
              <Link href="/">Return to workspace</Link>
            </Empty>
          )
        ) : (
          <div key={project.id} className="section-content">
            {(section === 'overview' || section === 'si') && <Overview project={project} base={base} />}
            {section === 'research' && <Research project={project} base={base} />}
            {section === 'answer-cohorts' && <AnswerCohorts projectId={project.id} base={base} />}
            {section === 'runs' &&
              (path[3] ? (
                <Result key={path[3]} project={project} runId={path[3]} base={base} />
              ) : (
                <History project={project} base={base} />
              ))}
            {section === 'schedules' && <Schedules project={project} base={base} />}
            {section === 'alerts' && <Alerts key={project.id} projectId={project.id} base={base} />}
            {section === 'audit-history' && <AuditHistory base={base} projectId={project.id} />}
            {section === 'briefs' && <Briefs project={project} base={base} />}
            {section === 'reports' && <ProjectReports projectId={project.id} />}
            {section === 'content' && <Content key={project.id} project={project} base={base} />}
            {section === 'mentions' && <Mentions key={project.id} project={project} base={base} />}
            {section === 'submissions' && <Submissions key={project.id} project={project} />}
            {section === 'press' && <PressReleases key={project.id} project={project} />}
            {section === 'agency-reports' && <AgencyReports projectId={project.id} />}
            {section === 'providers' && <Providers />}
            {section === 'saved-views' && <SavedViews projectId={project.id} base={base} />}
            {section === 'watchlist' && <Watchlist project={project} base={base} />}
            {section === 'actions' && <Actions project={project} base={base} />}
          </div>
        )}
      </main>
    </div>
  );
}
