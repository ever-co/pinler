import { Logger } from '@nestjs/common';
import { readDemoConfig } from './demo.js';

export interface QueueJobs<T> {
  name: string;
  parallel: number;
  claim: () => Promise<T | undefined>;
  run: (item: T, signal: AbortSignal) => Promise<void>;
  // Runs before each round of claims, for example to settle items a crashed process left behind.
  prepare?: () => Promise<void>;
  lost: string;
  unavailable: string;
}

// Claims queued work every few seconds and runs a few items at once. Shutdown stops claiming and waits
// for the items already running, which see the abort signal.
export class QueueWorker<T> {
  private readonly logger: Logger;
  private readonly running = new Set<Promise<void>>();
  private readonly stop = new AbortController();
  private timer?: NodeJS.Timeout;
  private claiming = false;
  // Every queued job reads or writes an outside service, which a demo never does.
  private readonly off = readDemoConfig() !== null;

  constructor(private readonly jobs: QueueJobs<T>) {
    this.logger = new Logger(jobs.name);
  }

  start(intervalMs = 5_000) {
    if (this.off) return;
    this.timer = setInterval(() => void this.wake(), intervalMs);
    this.timer.unref();
    void this.wake();
  }

  async shutdown() {
    clearInterval(this.timer);
    this.stop.abort();
    await Promise.all(this.running);
  }

  async wake() {
    const unavailable = this.off || this.stop.signal.aborted;
    if (unavailable || this.claiming) return;
    this.claiming = true;
    try {
      await this.jobs.prepare?.();
      while (this.running.size < this.jobs.parallel && !this.stop.signal.aborted) {
        const item = await this.jobs.claim();
        if (!item) break;
        const work = this.jobs.run(item, this.stop.signal)
          .catch(() => this.logger.error(this.jobs.lost))
          .finally(() => { this.running.delete(work); });
        this.running.add(work);
      }
    } catch {
      this.logger.error(this.jobs.unavailable);
    } finally {
      this.claiming = false;
    }
  }
}
