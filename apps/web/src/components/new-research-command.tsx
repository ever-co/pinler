'use client';

import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import { operationName, type Provider, type Run } from '../lib/models';
import {
  EstimateNotice,
  ProviderFields,
  ProviderPicker,
  researchPayload,
  type RunEstimate
} from './research';
import { ErrorMessage } from './shared';

type Review = {
  payload: ReturnType<typeof researchPayload>;
  providerName: string;
  labels: Record<string, string>;
  estimate: RunEstimate;
};

function EstimateForm({
  provider,
  capability,
  base,
  onReview
}: {
  provider: Provider;
  capability: string;
  base: string;
  onReview: (review: Review) => void;
}) {
  const estimate = useMutation({
    mutationFn: async (form: FormData): Promise<Review> => {
      const payload = researchPayload(provider, capability, form);
      return {
        payload,
        providerName: provider.name,
        labels: Object.fromEntries(
          (provider.operations?.[capability]?.fields ?? []).map((field) => [field.name, field.label])
        ),
        estimate: await research<RunEstimate>(base + '/estimates', 'POST', payload)
      };
    }
  });
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        estimate.mutate(new FormData(event.currentTarget), { onSuccess: onReview });
      }}
    >
      <fieldset disabled={estimate.isPending}>
        <ProviderFields provider={provider} capability={capability} />
        <button type="submit" className="primary">
          {estimate.isPending ? 'Estimating…' : 'Estimate run'}
        </button>
      </fieldset>
      <ErrorMessage error={estimate.error} />
    </form>
  );
}

export function NewResearchCommand({
  projectId,
  requestKey,
  onFollow
}: {
  projectId: string;
  requestKey: string;
  onFollow: () => void;
}) {
  const base = 'projects/' + encodeURIComponent(projectId);
  const cache = useQueryClient();
  const [review, setReview] = useState<Review | null>(null);
  const estimateHeading = useRef<HTMLHeadingElement>(null);
  const evidenceLink = useRef<HTMLAnchorElement>(null);
  const run = useMutation({
    mutationFn: (confirmed: Review) => research<Run>(base + '/runs', 'POST', confirmed.payload, requestKey),
    onSuccess: (saved) => {
      cache.setQueryData(['run', projectId, saved.id], saved);
      for (const key of ['runs', 'dashboard', 'actions']) {
        void cache.invalidateQueries({ queryKey: [key, projectId] });
      }
      void cache.invalidateQueries({ queryKey: ['usage'] });
    }
  });
  useEffect(() => {
    if (run.data) evidenceLink.current?.focus();
    else if (review) estimateHeading.current?.focus();
  }, [review, run.data]);
  if (run.data)
    return (
      <div className="stack">
        <p role="status">Research run submitted.</p>
        <Link
          ref={evidenceLink}
          href={'/' + base + '/runs/' + encodeURIComponent(run.data.id)}
          onClick={onFollow}
        >
          Open research evidence
        </Link>
      </div>
    );
  return (
    <div className="assistant-research">
      <div hidden={!!review}>
        <ProviderPicker>
          {(provider, capability) => (
            <EstimateForm provider={provider} capability={capability} base={base} onReview={setReview} />
          )}
        </ProviderPicker>
      </div>
      {review && (
        <section className="stack" aria-label="Research run estimate">
          <h4 ref={estimateHeading} tabIndex={-1}>
            {review.providerName} · {operationName(review.payload.capability)}
          </h4>
          <EstimateNotice estimate={review.estimate} />
          {Object.keys(review.payload.input).length > 0 && (
            <details>
              <summary>Review inputs</summary>
              <dl className="review-inputs">
                {Object.entries(review.payload.input).map(([name, value]) => (
                  <div key={name}>
                    <dt>{review.labels[name] ?? name}</dt>
                    <dd>{typeof value === 'object' ? JSON.stringify(value, null, 2) : String(value)}</dd>
                  </div>
                ))}
              </dl>
            </details>
          )}
          <div className="actions">
            <button className="primary" disabled={run.isPending} onClick={() => run.mutate(review)}>
              {run.isPending ? 'Submitting…' : 'Confirm research run'}
            </button>
            <button
              disabled={run.isPending}
              onClick={() => {
                run.reset();
                setReview(null);
              }}
            >
              Edit inputs
            </button>
          </div>
          <ErrorMessage error={run.error} />
        </section>
      )}
    </div>
  );
}
