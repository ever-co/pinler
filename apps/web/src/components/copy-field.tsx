'use client';
import { useState } from 'react';

interface Props {
  label: string;
  value: string;
  copyLabel?: string;
  className?: string;
  type?: 'text' | 'password';
}

export function CopyField({ label, value, copyLabel = 'Copy ' + label.toLowerCase(), className, type = 'text' }: Props) {
  const [copied, setCopied] = useState(false);
  const [message, setMessage] = useState('');
  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
    } catch {
      setMessage('Select and copy the value in the field.');
    }
  }
  return (
    <div className={className}>
      <label>
        {label}
        <input readOnly type={type} value={value} onFocus={(e) => e.currentTarget.select()} />
      </label>
      <button type="button" onClick={() => void copy()}>
        {copied ? 'Copied' : copyLabel}
      </button>
      {message && <p role="status">{message}</p>}
    </div>
  );
}
