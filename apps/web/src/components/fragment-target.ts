'use client';
import { useEffect, useRef } from 'react';

// Content that arrives after the client-side route has already processed the URL fragment misses the browser's own
// jump, so the page scrolls to the element once the content is there.
export function useFragmentTarget(prefix: string, ready: unknown) {
  const opened = useRef('');
  useEffect(() => {
    if (!ready) return;
    const id = window.location.hash.slice(1);
    if (!id.startsWith(prefix) || opened.current === id) return;
    const target = document.getElementById(id);
    if (!target) return;
    const frame = requestAnimationFrame(() => {
      target.scrollIntoView({ block: 'center' });
      target.focus({ preventScroll: true });
      opened.current = id;
    });
    return () => cancelAnimationFrame(frame);
  }, [prefix, ready]);
}
