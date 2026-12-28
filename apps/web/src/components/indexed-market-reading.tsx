import { indexedPlatformNames, type Observation } from '../lib/models';
import styles from './evidence.module.css';

export function marketObservationLabel(o: Observation) {
  if (o.kind === 'market-source-domain') return 'Indexed source domain';
  if (o.kind === 'market-mention-month') return 'Indexed source month';
  if (o.kind === 'collection-receipt' && o.details?.scope === 'supplier-answer-index')
    return 'Index receipt';
}

const countFormat = new Intl.NumberFormat('en');
function count(value: unknown) {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
    ? countFormat.format(value)
    : 'Unavailable';
}

export function IndexedMarketReading({ observation }: { observation: Observation }) {
  const { kind, value, details } = observation;
  const platform =
    typeof details?.platform === 'string' ? indexedPlatformNames[details.platform] : undefined;
  return (
    <dl className={styles.indexMetrics}>
      {kind === 'collection-receipt' ? (
        <>
          <div>
            <dt>Supplier calls</dt>
            <dd>{count(value)}</dd>
          </div>
          <div>
            <dt>Rows returned</dt>
            <dd>{count(details?.returnedRows)}</dd>
          </div>
          {Object.entries({
            Topic: details?.keyword,
            'Source domain': details?.target,
            From: details?.dateFrom,
            Through: details?.dateTo,
            Location: details?.location,
            Language: details?.language
          }).map(
            ([label, metric]) =>
              (typeof metric === 'string' || typeof metric === 'number') && (
                <div key={label}>
                  <dt>{label}</dt>
                  <dd>{String(metric)}</dd>
                </div>
              )
          )}
        </>
      ) : (
        <>
          <div>
            <dt>Indexed mentions</dt>
            <dd>{count(value)}</dd>
          </div>
          <div>
            <dt>AI search volume</dt>
            <dd>{count(details?.aiSearchVolume)}</dd>
          </div>
        </>
      )}
      {platform && (
        <div>
          <dt>Index platform</dt>
          <dd>{platform}</dd>
        </div>
      )}
    </dl>
  );
}
