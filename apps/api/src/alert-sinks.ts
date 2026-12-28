import { createRequire } from 'node:module';
import type { ResearchAlertSink } from '@ever-pinler/plugin-sdk';
import { Injectable } from '@nestjs/common';

export const inboxId = 'inbox';
const slug = /^[a-z][a-z0-9-]{0,63}$/;
@Injectable()
export class AlertSinks {
  private readonly extensions = new Map<string, ResearchAlertSink>();
  private readonly grants: Record<string, string[]>;

  constructor() {
    const load = createRequire(import.meta.url);
    for (const module of (process.env.PINLER_ALERT_SINK_MODULES ?? '')
      .split(',')
      .map((v) => v.trim())
      .filter(Boolean)) {
      const loaded = load(module);
      const sink = loaded.default ?? loaded;
      if (
        sink.version !== 1 ||
        sink.capability !== 'receive-research-alert' ||
        typeof sink.id !== 'string' ||
        !slug.test(sink.id) ||
        sink.id === inboxId ||
        this.extensions.has(sink.id) ||
        typeof sink.name !== 'string' ||
        !sink.name.trim() ||
        typeof sink.deliver !== 'function'
      )
        throw new Error('Invalid or duplicate research alert sink.');
      this.extensions.set(sink.id, sink);
    }
    this.grants = JSON.parse(process.env.PINLER_ALERT_SINK_GRANTS || '{}');
    if (
      !this.grants ||
      Array.isArray(this.grants) ||
      typeof this.grants !== 'object' ||
      Object.values(this.grants).some(
        (ids) => !Array.isArray(ids) || ids.some((id) => typeof id !== 'string' || !slug.test(id)),
      )
    )
      throw new Error('Invalid tenant research alert sink grants.');
  }

  allowed(tenant: string, id: string) {
    return (
      id === inboxId ||
      (Object.hasOwn(this.grants, tenant) && this.grants[tenant].includes(id) && this.extensions.has(id))
    );
  }

  list(tenant: string) {
    const installed = [...this.extensions.values()].filter((s) => this.allowed(tenant, s.id));
    return [
      { id: inboxId, name: 'Project inbox', version: 1, capability: 'receive-research-alert', external: false },
      ...installed.map(({ id, name, version, capability }) => ({ id, name, version, capability, external: true })),
    ];
  }

  get(tenant: string, id: string) {
    return this.allowed(tenant, id) ? this.extensions.get(id) : undefined;
  }
}
