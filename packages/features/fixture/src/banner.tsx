// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';

export default function Banner() {
  const frame = useFrame();
  return (
    <section class="notice" aria-label="Account">
      <p>This workspace is kept until {frame.boot().visitor?.expiresAt ?? frame.boot().demo?.role}.</p>
    </section>
  );
}
