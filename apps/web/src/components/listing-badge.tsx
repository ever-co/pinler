'use client';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { listingBadgeCode, listingBadgeImagePath, type ListingBadge } from '../lib/submissions';
import { CopyField } from './copy-field';
import { ErrorMessage } from './shared';
import styles from './submissions.module.css';

export function ListingBadgePanel({ project }: { project: Project }) {
  const client = useQueryClient();
  const path = 'projects/' + project.id + '/submissions/badge';
  const queryKey = ['listing-badge', project.id];
  const badge = useQuery({
    queryKey,
    queryFn: ({ signal }) => research<ListingBadge>(path, 'GET', undefined, undefined, signal)
  });
  const keep = (current: ListingBadge) => client.setQueryData(queryKey, current);
  const turnOn = useMutation({ mutationFn: () => research<ListingBadge>(path, 'POST', {}), onSuccess: keep });
  const turnOff = useMutation({ mutationFn: () => research<ListingBadge>(path, 'DELETE'), onSuccess: keep });
  const busy = turnOn.isPending || turnOff.isPending;
  const badgeId = badge.data?.badgeId;
  return (
    <div className={styles.draft + ' ' + styles.share}>
      <p className="muted">
        A badge for your README or website that says on how many sites your product is listed. It opens a public page with
        the product&apos;s name and summary and each live listing. Drafts and closed entries stay private.
      </p>
      <ErrorMessage error={badge.error ?? turnOn.error ?? turnOff.error} />
      {badge.isPending && <p role="status">Checking the badge…</p>}
      {badgeId && <BadgeCode key={badgeId} badgeId={badgeId} />}
      {badge.data && (
        <div className={styles.badgeActions}>
          {!badgeId && <button className="primary" disabled={busy} onClick={() => turnOn.mutate()}>Turn on the badge</button>}
          {badgeId && <button disabled={busy} onClick={() => turnOn.mutate()}>Replace the address</button>}
          {badgeId && <button disabled={busy} onClick={() => turnOff.mutate()}>Turn off the badge</button>}
        </div>
      )}
    </div>
  );
}

function BadgeCode({ badgeId }: { badgeId: string }) {
  const code = listingBadgeCode(window.location.origin, badgeId);
  return (
    <>
      <a className={styles.badge} href={'/listed/' + badgeId} target="_blank" rel="noreferrer">
        <img src={listingBadgeImagePath(badgeId)} height={20} alt="Open the public listings page" />
      </a>
      <CopyField className={styles.record} label="Markdown" copyLabel="Copy Markdown" value={code.markdown} />
      <CopyField className={styles.record} label="HTML" copyLabel="Copy HTML" value={code.html} />
      <p className="muted">
        The number follows Pinler&apos;s listing checks, and a README can show an older one for up to an hour. Replacing the
        address or turning the badge off breaks the image wherever you pasted it.
      </p>
    </>
  );
}
