// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import { ProductLogo } from '../shared/product.tsx';
import { text } from '../texts/texts.ts';
import styles from './report.module.css';

export interface ReportProps {
  /** Makes the product's name a link, on a page that strangers read. */
  productAddress?: string;
  /** Links and buttons beside the name of the product. They stay off the paper. */
  actions?: JSX.Element;
  children: JSX.Element;
}

/** A page made to be printed or shared. It stands outside the workspace, and on paper it is always light. */
export function Report(props: ReportProps) {
  return (
    <main id="content" class={styles.report}>
      <header class={styles.header}>
        <Show when={props.productAddress} fallback={<ProductLogo />}>
          {(address) => (
            <a href={address()} aria-label={text('product')}>
              <ProductLogo />
            </a>
          )}
        </Show>
        <Show when={props.actions}>{(actions) => <div class={styles.actions}>{actions()}</div>}</Show>
      </header>
      {props.children}
    </main>
  );
}

/** Opens the print window of the browser, which also saves as PDF. */
export function PrintButton(props: { disabled?: boolean }) {
  return (
    <button type="button" class="primary" disabled={props.disabled} onClick={() => window.print()}>
      {text('print')}
    </button>
  );
}

export interface ReportCount {
  id: string;
  label: string;
  count: number;
}

/** The numbers of a report in one line. */
export function ReportCounts(props: { label: string; counts: readonly ReportCount[] }) {
  return (
    <dl class={styles.counts} aria-label={props.label}>
      <For each={props.counts} keyed={(item) => item.id}>
        {(item) => (
          <div>
            <dt>{item().label}</dt>
            <dd>{item().count}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

/** A part of a report with a heading of its own. */
export function ReportSection(props: { id: string; title: string; children: JSX.Element }) {
  return (
    <section class={styles.section} aria-labelledby={props.id}>
      <h2 id={props.id}>{props.title}</h2>
      {props.children}
    </section>
  );
}

/** A table cell for a web address: it may break anywhere, so a long one never widens the paper. */
export function AddressCell(props: { children: JSX.Element }) {
  return <td class={styles.address}>{props.children}</td>;
}

/** A second line under the content of a cell. */
export function CellNote(props: { children: JSX.Element }) {
  return <span class={styles.note}>{props.children}</span>;
}
