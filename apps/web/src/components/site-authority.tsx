import { changeText, countText, measuredLine, rankText, type SiteAuthority } from '../lib/authority';
import { useProviders } from './research';
import { Empty, ProjectLink } from './shared';

const pending = '—';

function AuthorityFigures({ authority }: { authority: SiteAuthority | undefined }) {
  const providers = useProviders();
  let score = pending;
  let domains = pending;
  let line = 'Reading the latest measurement.';
  if (authority) {
    score = rankText(authority.latest);
    domains = countText(authority.latest.referringDomains);
    const supplier = providers.data?.find((provider) => provider.id === authority.latest.providerId);
    line = measuredLine(authority, supplier?.name);
  }
  return (
    <>
      <div className="summary-band">
        <div>
          <span>Authority score</span>
          <strong>{score}</strong>
          <span>Change {changeText(authority?.change?.rank)}</span>
        </div>
        <div>
          <span>Referring domains</span>
          <strong>{domains}</strong>
          <span>Change {changeText(authority?.change?.referringDomains)}</span>
        </div>
      </div>
      <p className="muted">{line}</p>
    </>
  );
}

function AuthorityBody({ authority }: { authority: SiteAuthority | null | undefined }) {
  if (authority === null) {
    return (
      <Empty title="No backlink measurement yet">
        <p>Run backlink research on your own domain to record its authority score and referring domains.</p>
      </Empty>
    );
  }
  return <AuthorityFigures authority={authority} />;
}

// An older API answers without the field: the panel stays hidden then, and while the dashboard failed to load.
export function SiteAuthorityPanel({
  base,
  authority,
  loading
}: {
  base: string;
  authority: SiteAuthority | null | undefined;
  loading: boolean;
}) {
  const unavailable = authority === undefined && !loading;
  if (unavailable) return null;
  return (
    <section className="panel site-authority">
      <div className="panel-title">
        <h2>Site authority</h2>
        <ProjectLink base={base} route="research">
          Measure backlinks
        </ProjectLink>
      </div>
      <AuthorityBody authority={authority} />
    </section>
  );
}
