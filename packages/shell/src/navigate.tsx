// SPDX-License-Identifier: Apache-2.0
import { useNavigate } from '@solidjs/router';
import { onSettled } from 'solid-js';

/** Goes on to another address. The one it stands at is replaced, so "back" does not end here again. */
export function Navigate(props: { to: string }) {
  const navigate = useNavigate();
  onSettled(() => navigate(props.to, { replace: true }));
  return null;
}
