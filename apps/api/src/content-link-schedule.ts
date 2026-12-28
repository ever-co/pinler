import { Inject, Injectable, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, eq, gt, lte, sql } from 'drizzle-orm';
import { ContentLinkPagesService } from './content-link-pages.service.js';
import { ResearchDatabase } from './database.js';
import { QueueWorker } from './queue-worker.js';
import { contentSettings, projects } from './schema.js';

interface DueRead { projectId: string; tenant: string }

// A read that never finishes, for example when the process stops, is claimed again once this has passed.
const readLease = 15 * 60_000;
const checkEvery = 60_000;

@Injectable()
export class ContentLinkScheduleService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ContentLinkPagesService) private readonly pages: ContentLinkPagesService) {}
  private get db() { return this.storage.db; }

  async claim(): Promise<DueRead | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ projectId: contentSettings.projectId, tenant: projects.tenant })
        .from(contentSettings).innerJoin(projects, eq(projects.id, contentSettings.projectId))
        .where(and(gt(contentSettings.linkRefreshDays, 0), lte(contentSettings.linkRefreshDueAt, sql`now()`)))
        .orderBy(asc(contentSettings.linkRefreshDueAt), asc(contentSettings.projectId)).limit(1)
        .for('update', { of: contentSettings, skipLocked: true });
      if (!row) return undefined;
      await tx.update(contentSettings).set({ linkRefreshDueAt: new Date(Date.now() + readLease) })
        .where(eq(contentSettings.projectId, row.projectId));
      return row;
    });
  }

  // The next read counts from this one, with the period the settings hold when it ends.
  async read(due: DueRead) {
    try {
      await this.pages.refresh(due.tenant, due.projectId, 'scheduled');
    } finally {
      const days = contentSettings.linkRefreshDays;
      const next = sql`case when ${days} > 0 then now() + ${days} * interval '1 day' else null end`;
      await this.db.update(contentSettings).set({ linkRefreshDueAt: next })
        .where(eq(contentSettings.projectId, due.projectId));
    }
  }
}

@Injectable()
export class ContentLinkScheduler implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<DueRead>;

  constructor(@Inject(ContentLinkScheduleService) schedule: ContentLinkScheduleService) {
    this.worker = new QueueWorker({
      name: ContentLinkScheduler.name,
      parallel: 1,
      claim: () => schedule.claim(),
      run: due => schedule.read(due),
      lost: 'A scheduled read of the pages to link to could not be recorded.',
      unavailable: 'The scheduled reads of the pages to link to could not be checked. They will be checked again.',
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
