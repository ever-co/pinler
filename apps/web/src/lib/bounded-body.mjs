export async function readBoundedText(body, limit) {
  const reader = body?.getReader();
  if (!reader) return '';
  const bytes = new Uint8Array(limit);
  let size = 0;
  try {
    for (;;) {
      const part = await reader.read();
      if (part.done) return new TextDecoder().decode(bytes.subarray(0, size));
      if (part.value.byteLength > limit - size) {
        await reader.cancel();
        return null;
      }
      bytes.set(part.value, size);
      size += part.value.byteLength;
    }
  } finally {
    reader.releaseLock();
  }
}
