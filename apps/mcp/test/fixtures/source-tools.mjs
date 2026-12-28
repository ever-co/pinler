import { readdirSync, readFileSync } from 'node:fs';

const sources = new URL('../../src/', import.meta.url);

export function sourceTools() {
  return readdirSync(sources)
    .filter((file) => file.endsWith('.ts'))
    .flatMap((file) => [...readFileSync(new URL(file, sources), 'utf8').matchAll(/registerTool\(\s*'([a-z_]+)'/g)])
    .map((match) => match[1]);
}
