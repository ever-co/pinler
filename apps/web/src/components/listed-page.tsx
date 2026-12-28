import type { ReactNode } from 'react';
import { safeUrl } from '../lib/models';
import { displayDate, listedOn, type ListingBadgeEvidence, type ListingEvidence } from '../lib/submissions';
import { ProductLogo } from './product-logo';
import styles from './submission-report.module.css';

export function ListedFrame({ children }: { children: ReactNode }) {
  return (
    <main className={styles.report}>
      <header className={styles.header}>
        <a href="https://pinler.com" aria-label="Ever Pinler">
          <ProductLogo />
        </a>
      </header>
      {children}
    </main>
  );
}

export function ListedPage({ evidence }: { evidence: ListingBadgeEvidence }) {
  const { product, entries } = evidence;
  return (
    <ListedFrame>
      <h1>{'Where ' + product.name + ' is listed'}</h1>
      <p>{product.summary}</p>
      <p className="muted">{listedOn(evidence.listed)} Pinler reads each listing again to check it is still there.</p>
      {entries.length > 0 && (
        <div className="table-scroll">
          <table aria-label="Listings">
            <thead>
              <tr>
                <th>Site</th>
                <th>Listing</th>
                <th>Listed since</th>
                <th>Last checked</th>
              </tr>
            </thead>
            <tbody>
              {entries.map((entry, index) => (
                <ListingRow key={index} entry={entry} />
              ))}
            </tbody>
          </table>
        </div>
      )}
    </ListedFrame>
  );
}

function ListingRow({ entry }: { entry: ListingEvidence }) {
  const address = safeUrl(entry.address ?? undefined);
  let checked = 'Not yet';
  if (entry.lastCheckedAt) checked = displayDate(entry.lastCheckedAt);
  return (
    <tr>
      <td>{entry.destination ?? 'A site Pinler no longer follows'}</td>
      <td className={styles.address}>
        {address && <a href={address} rel="nofollow noreferrer">{address}</a>}
        {!address && 'Not recorded'}
      </td>
      <td>{displayDate(entry.listedSince)}</td>
      <td>{checked}</td>
    </tr>
  );
}
