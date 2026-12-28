import { Inject, Injectable, Logger, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { DemoMode } from './demo.js';
import { SubmissionDigest } from './submission-digest.js';
import { SubmissionsService } from './submissions.service.js';

const defaultCheckHours = 6;
const batch = 5;

function checkHours() {
  const value = Number(process.env.PINLER_SUBMISSION_CHECK_HOURS ?? defaultCheckHours);
  if (!Number.isFinite(value) || value <= 0) return defaultCheckHours;
  return value;
}

// Sends the entries a person asked Pinler to send, then follows every sent pull request and issue on GitHub
// until it is merged, closed or needs its author, and every server published to the MCP registry while it is listed.
// Last, it records the weekly summary of every project whose summary is due.
@Injectable()
export class SubmissionTracker implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly logger = new Logger(SubmissionTracker.name);
  private timer?: NodeJS.Timeout;
  private pending?: Promise<void>;

  constructor(@Inject(SubmissionsService) private readonly submissions: SubmissionsService,
    @Inject(SubmissionDigest) private readonly digest: SubmissionDigest,
    @Inject(DemoMode) private readonly demo: DemoMode = new DemoMode()) {}

  onApplicationBootstrap() {
    // The demo lists products on real destinations, whose pages it never reads.
    if (this.demo.enabled) return;
    this.timer = setInterval(() => void this.wake(), 60_000);
    this.timer.unref();
  }

  async beforeApplicationShutdown() {
    clearInterval(this.timer);
    await this.pending;
  }

  wake() {
    if (!this.pending) {
      this.pending = this.sweep()
        .catch(() => this.logger.error('Sent submissions could not be checked.'))
        .finally(() => { this.pending = undefined; });
    }
    return this.pending;
  }

  private async sweep() {
    const sending = await this.submissions.claimSending(batch);
    for (const row of sending) {
      try {
        await this.submissions.sendRow(row);
      } catch {
        this.logger.warn('An approved submission could not be sent. It is tried again at the next interval.');
      }
    }
    const checkedBefore = new Date(Date.now() - checkHours() * 3_600_000);
    const due = await this.submissions.claimDue(batch, checkedBefore);
    for (const row of due) {
      try {
        await this.submissions.checkRow(row);
      } catch {
        this.logger.warn('A sent submission could not be checked. It is tried again at the next interval.');
      }
    }
    try {
      await this.digest.sendDue();
    } catch {
      this.logger.warn('The weekly submissions summary could not be recorded. It is tried again at the next interval.');
    }
  }
}
