import { Inject, Injectable, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { OutreachService, type ThreadRow } from './outreach.service.js';
import { QueueWorker } from './queue-worker.js';

const defaultCheckHours = 24;
const checkEvery = 60_000;

function checkHours() {
  const value = Number(process.env.PINLER_PLACEMENT_CHECK_HOURS ?? defaultCheckHours);
  if (!Number.isFinite(value) || value <= 0) return defaultCheckHours;
  return value;
}

// Reads every agreed and live mention's page again once a day, so a page that adds or drops the product is seen
// without anyone asking.
@Injectable()
export class PlacementTracker implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ThreadRow>;

  constructor(@Inject(OutreachService) outreach: OutreachService) {
    this.worker = new QueueWorker({
      name: PlacementTracker.name,
      parallel: 1,
      claim: () => outreach.claimPlacement(new Date(Date.now() - checkHours() * 3_600_000)),
      run: row => outreach.recheckPlacement(row),
      lost: 'A mention page could not be checked. It is checked again tomorrow.',
      unavailable: 'Mention pages could not be checked. They will be checked again.',
    });
  }

  onApplicationBootstrap() {
    this.worker.start(checkEvery);
  }

  beforeApplicationShutdown() {
    return this.worker.shutdown();
  }

  wake() {
    return this.worker.wake();
  }
}
