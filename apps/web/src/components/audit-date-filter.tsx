'use client';
import { useId, useState, type FormEvent } from 'react';
import type { AuditDates } from '../lib/audit-history';
import style from './audit-history.module.css';

export function AuditDateFilter({ dates, apply }: { dates: AuditDates; apply: (value: AuditDates) => void }) {
  const [draft, setDraft] = useState(dates);
  const [error, setError] = useState('');
  const errorId = useId();
  function submit(event: FormEvent) {
    event.preventDefault();
    if (draft.from && draft.to && draft.to < draft.from) {
      setError('The end date must follow or equal the start date.');
      return;
    }
    setError('');
    apply(draft);
  }
  return (
    <>
      <form onSubmit={submit} className={style.filters} aria-label="Audit dates in UTC">
        <label>
          From
          <input type="date" value={draft.from} onChange={(e) => setDraft({ ...draft, from: e.target.value })} />
        </label>
        <label>
          To
          <input
            type="date"
            value={draft.to}
            aria-invalid={error ? true : undefined}
            aria-describedby={error ? errorId : undefined}
            onChange={(e) => setDraft({ ...draft, to: e.target.value })}
          />
        </label>
        <button type="submit">Apply dates</button>
      </form>
      {error && <p id={errorId} className="notice error" role="alert">{error}</p>}
    </>
  );
}
