'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { collectPages, research } from '../lib/client';
import { displayTime } from '../lib/models';
import { AgencySummary } from './agency-summary';
import { IssuedToken } from './issued-token';
import { ErrorMessage } from './shared';
import styles from './agency.module.css';

interface Report {
  id: string;
  title: string;
  shareExpiresAt: string | null;
  inviteExpiresAt: string | null;
}
interface Source {
  approvalId: string;
  label: string;
  approvedAt: string;
  reportTitle: string;
}
interface Issued {
  token: string;
  expiresAt: string;
}
interface Invitation {
  id: string;
  title: string;
  ownerDomain: string;
  dataset: 'answer-citation-evidence';
  expiresAt: string;
}
const field = (form: HTMLFormElement, key: string) => String(new FormData(form).get(key) ?? '').trim();

function ManageReport({ projectId, report }: { projectId: string; report: Report }) {
  const api = 'projects/' + projectId + '/agency-reports/' + report.id;
  const queryClient = useQueryClient();
  const [invite, setInvite] = useState<Issued | null>(null);
  const [shared, setShared] = useState<Issued | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const sources = useQuery({
    queryKey: ['agency-sources', projectId, report.id],
    queryFn: ({ signal }) => collectPages<Source>(api + '/sources', signal),
  });
  const selected = picked.filter((id) => sources.data?.some((source) => source.approvalId === id));
  function refresh() {
    void queryClient.invalidateQueries({ queryKey: ['agency-reports', projectId] });
  }
  const createInvite = useMutation({
    mutationFn: () => research<Issued>(api + '/invitation', 'POST', {}),
    onSuccess: (link) => {
      setInvite(link);
      refresh();
    },
  });
  const stopInvite = useMutation({
    mutationFn: () => research(api + '/invitation', 'DELETE'),
    onSuccess: () => {
      setInvite(null);
      refresh();
    },
  });
  const createShare = useMutation({
    mutationFn: (hours: number) => research<Issued>(api + '/share', 'POST', { approvalIds: selected, hours }),
    onSuccess: (link) => {
      setShared(link);
      refresh();
    },
  });
  const stopShare = useMutation({
    mutationFn: () => research(api + '/share', 'DELETE'),
    onSuccess: () => {
      setShared(null);
      refresh();
    },
  });
  function issue(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    createShare.mutate(Number(field(event.currentTarget, 'hours')));
  }
  return (
    <>
      <section className="panel">
        <h2>Invite project owners</h2>
        <p>
          The owner of each source project reviews the report title and approves a public label for its citation
          counts.
        </p>
        <div className={styles.controls}>
          <button disabled={createInvite.isPending} onClick={() => createInvite.mutate()}>
            {report.inviteExpiresAt ? 'Replace invitation' : 'Create invitation'}
          </button>
          {report.inviteExpiresAt && (
            <button disabled={stopInvite.isPending} onClick={() => stopInvite.mutate()}>
              Revoke invitation
            </button>
          )}
        </div>
        {invite && <IssuedToken key={invite.expiresAt} label="Invitation code" value={invite.token} />}
        {report.inviteExpiresAt && (
          <p className="muted">Invitation expiry · {displayTime(report.inviteExpiresAt)}</p>
        )}
        <ErrorMessage error={createInvite.error || stopInvite.error} />
      </section>
      <section className="panel">
        <h2>Share approved counts</h2>
        <p>Select the source approvals this link may read. Creating a new link replaces the previous one.</p>
        <button onClick={() => void sources.refetch()} disabled={sources.isFetching}>
          Refresh approved sources
        </button>
        <ErrorMessage error={sources.error || createShare.error || stopShare.error} />
        {!sources.isPending && !sources.data?.length && <p>No project has approved a source for this report.</p>}
        <form onSubmit={issue}>
          <fieldset>
            <legend>Approved sources</legend>
            {sources.data?.map((source) => (
              <label key={source.approvalId} className="check">
                <input
                  type="checkbox"
                  checked={selected.includes(source.approvalId)}
                  onChange={(e) =>
                    setPicked(
                      e.target.checked
                        ? [...selected, source.approvalId]
                        : selected.filter((id) => id !== source.approvalId),
                    )
                  }
                />
                {source.label}
              </label>
            ))}
          </fieldset>
          <label>
            Link lifetime
            <select name="hours" defaultValue="168">
              <option value="24">1 day</option>
              <option value="168">7 days</option>
              <option value="720">30 days</option>
            </select>
          </label>
          <div className={styles.controls}>
            <button className="primary" disabled={!selected.length || createShare.isPending}>
              Issue shared link
            </button>
            {report.shareExpiresAt && (
              <button type="button" disabled={stopShare.isPending} onClick={() => stopShare.mutate()}>
                Revoke shared link
              </button>
            )}
          </div>
        </form>
        {shared && (
          <IssuedToken
            key={shared.expiresAt}
            label="Shared link"
            value={location.origin + '/shared/agency/' + report.id + '#' + shared.token}
          />
        )}
        {report.shareExpiresAt && (
          <p className="muted">Shared link expiry · {displayTime(report.shareExpiresAt)}</p>
        )}
      </section>
      <AgencySummary projectId={projectId} reportId={report.id} />
    </>
  );
}

function ProjectPermissions({ projectId }: { projectId: string }) {
  const api = 'projects/' + projectId;
  const client = useQueryClient();
  const [code, setCode] = useState('');
  const [pending, setPending] = useState<{ invitation: Invitation; token: string } | null>(null);
  const approvals = useQuery({
    queryKey: ['agency-approvals', projectId],
    queryFn: ({ signal }) => collectPages<Source>(api + '/agency-approvals', signal),
  });
  const preview = useMutation({
    mutationFn: (token: string) => research<Invitation>(api + '/agency-invitations/preview', 'POST', { token }),
    onSuccess: (invitation, token) => setPending({ invitation, token }),
  });
  function update() {
    void client.invalidateQueries({ queryKey: ['agency-approvals', projectId] });
  }
  const approve = useMutation({
    mutationFn: (label: string) => {
      if (!pending) throw new Error('Review the invitation first.');
      return research(api + '/agency-approvals', 'POST', {
        reportId: pending.invitation.id,
        token: pending.token,
        dataset: pending.invitation.dataset,
        label,
      });
    },
    onSuccess: () => {
      setCode('');
      setPending(null);
      update();
    },
  });
  const withdraw = useMutation({
    mutationFn: (approvalId: string) => research(api + '/agency-approvals/' + approvalId, 'DELETE'),
    onSuccess: update,
  });
  return (
    <section className="panel">
      <h2>This project’s approvals</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setPending(null);
          preview.mutate(code);
        }}
      >
        <label>
          Source invitation code
          <input
            type="password"
            autoComplete="off"
            value={code}
            required
            onChange={(e) => {
              setCode(e.target.value.trim());
              setPending(null);
            }}
          />
        </label>
        <button disabled={preview.isPending}>Review invitation</button>
      </form>
      {pending && pending.token === code && (
        <form
          className={styles.approval}
          onSubmit={(e) => {
            e.preventDefault();
            approve.mutate(field(e.currentTarget, 'alias'));
          }}
        >
          <h3>{pending.invitation.title}</h3>
          <p>Managing project · {pending.invitation.ownerDomain}</p>
          <p>
            Approve the eight aggregate citation-coverage counts for this project. The report owner may share those
            counts with readers under the label you enter.
          </p>
          <label>
            Shared project label
            <input name="alias" maxLength={80} required />
          </label>
          <label className="check">
            <input type="checkbox" required />I approve sharing this project’s citation counts.
          </label>
          <button className="primary" disabled={approve.isPending}>
            Approve project coverage
          </button>
        </form>
      )}
      <ErrorMessage error={preview.error || approve.error || approvals.error || withdraw.error} />
      {approvals.data?.map((item) => (
        <div className={styles.approval} key={item.approvalId}>
          <h3>{item.reportTitle}</h3>
          <p>Shared label · {item.label}</p>
          <button onClick={() => withdraw.mutate(item.approvalId)} disabled={withdraw.isPending}>
            Withdraw approval for {item.label}
          </button>
        </div>
      ))}
      {approvals.data?.length === 0 && <p>This project has no active agency approvals.</p>}
    </section>
  );
}
export function AgencyReports({ projectId }: { projectId: string }) {
  const [selected, setSelected] = useState('');
  const client = useQueryClient();
  const api = 'projects/' + projectId + '/agency-reports';
  const reports = useQuery({
    queryKey: ['agency-reports', projectId],
    queryFn: ({ signal }) => collectPages<Report>(api, signal),
  });
  const create = useMutation({
    mutationFn: (title: string) => research<Report>(api, 'POST', { title }),
    onSuccess: (report) => {
      setSelected(report.id);
      void client.invalidateQueries({ queryKey: ['agency-reports', projectId] });
    },
  });
  const report = reports.data?.find((r) => r.id === selected) ?? reports.data?.[0];
  return (
    <>
      <Link href={'/projects/' + projectId + '/reports'}>Project reports</Link>
      <section className="panel">
        <h2>Reports managed by this project</h2>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            create.mutate(field(e.currentTarget, 'title'));
          }}
        >
          <label>
            Public report title
            <input name="title" maxLength={100} required />
          </label>
          <button disabled={create.isPending}>Create agency report</button>
        </form>
        <ErrorMessage error={reports.error || create.error} />
        {report && (
          <label>
            Managed report
            <select value={report.id} onChange={(e) => setSelected(e.target.value)}>
              {reports.data?.map((r) => (
                <option value={r.id} key={r.id}>
                  {r.title}
                </option>
              ))}
            </select>
          </label>
        )}
      </section>
      <ProjectPermissions projectId={projectId} />
      {report && <ManageReport key={report.id} projectId={projectId} report={report} />}
    </>
  );
}
