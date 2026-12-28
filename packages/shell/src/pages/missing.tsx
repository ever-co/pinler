// SPDX-License-Identifier: Apache-2.0
import { Link } from '@ever-pinler/kit-ui';
import { text } from '../texts/texts.ts';
import { Notice } from './notice.tsx';

export function ToTheStart() {
  return (
    <Link href="/" class="button-link primary">
      {text('openWorkspace')}
    </Link>
  );
}

/** For an address that opens nothing. */
export function MissingPage() {
  return (
    <Notice title={text('missingTitle')} hint={text('missingHint')}>
      <ToTheStart />
    </Notice>
  );
}
