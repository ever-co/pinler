import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Injectable, type OnApplicationShutdown } from '@nestjs/common';
import { PGlite } from '@electric-sql/pglite';
import pg from 'pg';
import { drizzle as postgres } from 'drizzle-orm/node-postgres';
import { migrate as migratePostgres } from 'drizzle-orm/node-postgres/migrator';
import { drizzle as embedded } from 'drizzle-orm/pglite';
import { migrate as migrateEmbedded } from 'drizzle-orm/pglite/migrator';
import type { PgDatabase, PgQueryResultHKT } from 'drizzle-orm/pg-core';
import * as schema from './schema.js';

type Database = PgDatabase<PgQueryResultHKT, typeof schema>;
const migrationsFolder = fileURLToPath(new URL('../migrations/', import.meta.url));

@Injectable()
export class ResearchDatabase implements OnApplicationShutdown {
  private constructor(readonly db: Database, private readonly close: () => Promise<void>) {}

  static async connect(): Promise<ResearchDatabase> {
    if (process.env.DATABASE_URL || process.env.PINLER_DB_DRIVER === 'postgres') {
      const pool = new pg.Pool({ connectionString: process.env.DATABASE_URL, connectionTimeoutMillis: 10000 });
      const client = await pool.connect();
      try {
        // Every replica runs migrations before serving. Serialize all migration readers with the same session lock.
        await client.query("SELECT pg_advisory_lock(hashtext('ever-pinler-schema'))");
        try {
          await migratePostgres(postgres(client), { migrationsFolder });
        } finally {
          await client.query("SELECT pg_advisory_unlock(hashtext('ever-pinler-schema'))");
        }
      } catch (error) {
        client.release(true);
        await pool.end();
        throw error;
      }
      client.release();
      return new ResearchDatabase(postgres(pool, { schema }), () => pool.end());
    }
    const dataDir = process.env.PINLER_DATA_DIR || resolve('.pinler-data');
    if (dataDir !== 'memory://') await mkdir(dataDir, { recursive: true });
    const client = new PGlite(dataDir);
    const db = embedded(client, { schema });
    try {
      await migrateEmbedded(db, { migrationsFolder });
    } catch (error) {
      await client.close();
      throw error;
    }
    return new ResearchDatabase(db, () => client.close());
  }

  async onApplicationShutdown() { await this.close(); }
}
