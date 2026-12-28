import type { LookupAddress } from 'node:dns';
import { lookup } from 'node:dns/promises';

type Resolve = (host: string) => Promise<LookupAddress[]>;

export function resolveAddresses(host: string): Promise<LookupAddress[]> {
  return lookup(host, { all: true });
}

function lookupTimeout(): Error {
  return Object.assign(new Error('The host name could not be resolved in time.'), { code: 'EAI_AGAIN' });
}

// Node resolves host names on libuv's small thread pool, which file, zlib and crypto work share. A lookup cannot be
// cancelled, and a name server that never answers holds its thread for many seconds. The gate runs at most `slots`
// lookups at once, so the other threads stay free, and a caller stops waiting after `waitMs`.
export class LookupGate {
  private running = 0;
  private readonly queue: (() => void)[] = [];

  constructor(private readonly slots: number, private readonly waitMs: number, private readonly resolve: Resolve = resolveAddresses) {}

  readonly lookup = (host: string): Promise<LookupAddress[]> => {
    return new Promise((deliver, fail) => {
      let timer: NodeJS.Timeout | undefined;
      const start = () => {
        this.running++;
        this.resolve(host)
          .then(deliver, fail)
          .finally(() => {
            clearTimeout(timer);
            this.finish();
          });
      };
      timer = setTimeout(() => {
        this.leaveQueue(start);
        fail(lookupTimeout());
      }, this.waitMs);
      if (this.running < this.slots) start();
      else this.queue.push(start);
    });
  };

  private finish() {
    this.running--;
    const next = this.queue.shift();
    if (next) next();
  }

  private leaveQueue(start: () => void) {
    const index = this.queue.indexOf(start);
    if (index !== -1) this.queue.splice(index, 1);
  }
}
