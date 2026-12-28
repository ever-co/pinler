import { randomUUID } from 'node:crypto';
import { link, mkdir, open, readFile, unlink } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';

const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
export default {
  version: 1,
  capability: 'receive-research-alert',
  id: 'local-file',
  name: 'Local file receipts',
  async deliver(event, { signal }) {
    const base = process.env.PINLER_ALERT_FILE_DIR;
    if (!base || !isAbsolute(base) || !uuid.test(event.id) || !uuid.test(event.projectId))
      throw new Error('An absolute receipt directory and valid event identifiers are required.');
    signal.throwIfAborted();
    const dir = join(base, event.projectId);
    await mkdir(dir, { recursive: true, mode: 0o700 });
    const target = join(dir, event.id + '.json');
    const temporary = join(dir, '.' + event.id + '-' + randomUUID() + '.tmp');
    const data = JSON.stringify(event) + '\n';
    const file = await open(temporary, 'wx', 0o600);
    try {
      try {
        await file.writeFile(data, { signal });
        await file.sync();
      } finally {
        await file.close();
      }
      signal.throwIfAborted();
      // Publish a complete receipt atomically without replacing one from an earlier delivery.
      try {
        await link(temporary, target);
      } catch (error) {
        if (error.code !== 'EEXIST' || (await readFile(target, 'utf8')) !== data) throw error;
      }
    } finally {
      await unlink(temporary);
    }
  },
};
