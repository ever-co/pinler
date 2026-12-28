// SPDX-License-Identifier: Apache-2.0
import { Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import { text } from '../texts/texts.ts';
import { legalAddress } from './legal-address.ts';
import styles from './product.module.css';

/** The mark and the name of the product, read out once. */
export function ProductLogo() {
  return (
    <span class="brand-lockup" role="img" aria-label={text('product')}>
      <img src="/icon.svg" width="30" height="32" alt="" />
      <span class="brand-letters" aria-hidden="true" />
    </span>
  );
}

/** The source code of exactly this installation, where the server offers it. */
export function SourceDownload(props: { offered: boolean; class?: string; icon?: IconName }) {
  return (
    <Show when={props.offered}>
      <a class={props.class ?? 'source-download'} href="/source/ever-pinler-source.tar.gz" download>
        <Show when={props.icon}>{(name) => <Icon name={name()} />}</Show>
        {text('downloadSource')}
      </a>
    </Show>
  );
}

export interface LegalNoticeProps {
  /** The beginning of the sentence: "By continuing you". */
  opening: string;
  pages: { terms?: string; privacy?: string };
}

/** What a person agrees to. An installation without addresses of its own, or with none a browser opens, says nothing. */
export function LegalNotice(props: LegalNoticeProps) {
  const terms = () => legalAddress(props.pages.terms);
  const privacy = () => legalAddress(props.pages.privacy);
  const hasBoth = () => Boolean(terms() && privacy());
  // The links open in a new tab, so what was typed in the form stays.
  return (
    <Show when={terms() || privacy()}>
      <p class={styles.legal}>
        {props.opening}
        <Show when={terms()}>
          {(address) => (
            <>
              {text('agree')}
              <a href={address()} target="_blank" rel="noopener">
                {text('terms')}
              </a>
            </>
          )}
        </Show>
        <Show when={hasBoth()}>{text('and')}</Show>
        <Show when={privacy()}>
          {(address) => (
            <>
              {text('acknowledge')}
              <a href={address()} target="_blank" rel="noopener">
                {text('privacy')}
              </a>
            </>
          )}
        </Show>
        {text('sentenceEnd')}
      </p>
    </Show>
  );
}
