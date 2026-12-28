// SPDX-License-Identifier: Apache-2.0
import { differenceOf, positions, StatTile } from '@ever-pinler/kit-charts';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type PortfolioProject, readPortfolio } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { Show } from 'solid-js';
import styles from './overview.module.css';
import { createPeriod } from './period.tsx';
import { text } from './texts/texts.ts';

const dateWords = { timeZone: 'UTC', month: 'short', day: 'numeric' } as const;

function dateText(day: string) {
  return inBrowserLanguage.moment(new Date(`${day}T00:00:00Z`), dateWords);
}

/** The change of clicks as a signed share of the period before, for sorting; empty when there is nothing to compare. */
function clickChange(project: PortfolioProject): number | null {
  const { clicks } = project.now;
  const before = project.before.clicks;
  if (clicks === null || before === null || before === 0) return null;
  return (clicks - before) / before;
}

function ChangeCell(props: { project: PortfolioProject }) {
  const words = () => {
    const { clicks } = props.project.now;
    const before = props.project.before.clicks;
    if (clicks === null || before === null) return '—';
    const found = differenceOf(before, clicks, 'relative', inBrowserLanguage);
    const sign = { up: '+', down: '−', same: '' }[found.direction];
    return `${sign}${found.amount}`;
  };
  return <span class={styles.change}>{words()}</span>;
}

/** Made when the page draws: the module can be read before the texts of its feature are. */
function columnsOf(): Column<PortfolioProject>[] {
  return [
    {
      id: 'name',
      label: text('project'),
      value: (project) => project.name,
      always: true,
      filterable: true,
      cell: (project) => (
        <Link class="row-title" href={`/projects/${project.projectId}/overview`}>
          {project.name}
        </Link>
      ),
    },
    { id: 'domain', label: text('site'), value: (project) => project.domain, filterable: true },
    { id: 'clicks', label: text('clicks'), value: (project) => project.now.clicks, kind: 'number', filterable: true },
    { id: 'change', label: text('change'), value: clickChange, kind: 'number', cell: (project) => <ChangeCell project={project} /> },
    { id: 'position', label: text('averagePosition'), value: (project) => project.now.averagePosition, kind: 'number', numbers: positions },
    { id: 'mentions', label: text('mentions'), value: (project) => project.now.mentions, kind: 'number' },
    { id: 'keywords', label: text('keywords'), value: (project) => project.keywords, kind: 'number', hidden: true },
    { id: 'firstPage', label: text('firstPage'), value: (project) => project.firstPage, kind: 'number' },
  ];
}

function sumOf(projects: readonly PortfolioProject[], read: (project: PortfolioProject) => number | null) {
  return projects.reduce<number | null>((total, project) => {
    const value = read(project);
    if (value === null) return total;
    return (total ?? 0) + value;
  }, null);
}

/** Every project of the workspace side by side: the sums of the period above, one line per project below. */
export default function Portfolio() {
  const columns = columnsOf();
  const { period, Picker } = createPeriod();
  const portfolio = query(() => ({
    key: ['portfolio', period()],
    read: (signal) => readPortfolio({ query: { days: period() }, signal }),
    keepPrevious: true,
  }));
  const projects = () => portfolio.data()?.projects ?? [];
  const against = () => text('daysBefore', { count: period() });
  return (
    <div class={styles.page}>
      <div class={styles.top}>
        <Picker />
      </div>
      <ErrorMessage error={portfolio.error()} />
      <section class="tiles" aria-label={text('measures')}>
        <StatTile
          label={text('clicks')}
          value={sumOf(projects(), (project) => project.now.clicks)}
          before={sumOf(projects(), (project) => project.before.clicks)}
          against={against()}
          loading={portfolio.loading()}
        />
        <StatTile
          label={text('mentions')}
          value={sumOf(projects(), (project) => project.now.mentions)}
          before={sumOf(projects(), (project) => project.before.mentions)}
          against={against()}
          loading={portfolio.loading()}
        />
        <StatTile label={text('firstPage')} value={sumOf(projects(), (project) => project.firstPage)} loading={portfolio.loading()} />
      </section>
      <section class="panel">
        <div class={styles.heading}>
          <h2>{text('allProjects')}</h2>
          <Show when={portfolio.data()}>
            {(found) => <p class={styles.note}>{text('portfolioNote', { from: dateText(found().from), to: dateText(found().to) })}</p>}
          </Show>
        </div>
        <DataTable
          label={text('allProjects')}
          fileName="portfolio"
          rows={projects()}
          columns={columns}
          rowId={(project) => project.projectId}
          loading={portfolio.loading()}
          empty={text('noProjects')}
        />
      </section>
    </div>
  );
}
