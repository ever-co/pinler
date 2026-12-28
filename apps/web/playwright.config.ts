import { createHash, randomBytes } from 'node:crypto';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { defineConfig } from '@playwright/test';

const tokenKey = (process.env.PINLER_BROWSER_FIXTURE_KEY ??= randomBytes(32).toString('base64url'));
const secondToken = (process.env.PINLER_BROWSER_SECOND_KEY ??= randomBytes(32).toString('base64url'));
const reportsToken = (process.env.PINLER_BROWSER_REPORT_KEY ??= randomBytes(32).toString('base64url'));
const agencyToken = (process.env.PINLER_BROWSER_AGENCY_KEY ??= randomBytes(32).toString('base64url'));
const clientToken = (process.env.PINLER_BROWSER_AGENCY_CLIENT_KEY ??= randomBytes(32).toString('base64url'));
const packsToken = (process.env.PINLER_BROWSER_PACK_KEY ??= randomBytes(32).toString('base64url'));
const googleToken = (process.env.PINLER_BROWSER_GOOGLE_KEY ??= randomBytes(32).toString('base64url'));
const keywordsToken = (process.env.PINLER_BROWSER_KEYWORDS_KEY ??= randomBytes(32).toString('base64url'));
const siToken = (process.env.PINLER_BROWSER_SI_KEY ??= randomBytes(32).toString('base64url'));
const marketToken = (process.env.PINLER_BROWSER_MARKET_KEY ??= randomBytes(32).toString('base64url'));
const mentionsToken = (process.env.PINLER_BROWSER_MENTIONS_KEY ??= randomBytes(32).toString('base64url'));
const marketTransport = pathToFileURL(resolve(__dirname, 'tests/fixtures/market-index-transport.mjs')).href;
// Other sites' pages for the integrated run: the stand-in serves a few known paths and answers 503 for the rest.
const pitchPages = 'http://127.0.0.1:14312';
const pitchPagesServer = {
  command: 'node tests/fixtures/pitch-pages.mjs',
  url: pitchPages + '/salon-guides/best-booking-apps',
  reuseExistingServer: false
};
export function browserConfig(integrated: boolean) {
  return defineConfig({
    testDir: integrated ? 'tests/integrated' : 'tests/browser',
    workers: 1,
    retries: 0,
    use: {
      baseURL: 'http://localhost:14311',
      launchOptions: process.env.PINLER_TEST_BROWSER ? { executablePath: process.env.PINLER_TEST_BROWSER } : {},
      trace: 'retain-on-failure'
    },
    webServer: [
      {
        command: integrated ? `node --import ./test/fixtures/google-transport.mjs --import "${marketTransport}" dist/main.js` : 'node tests/browser-api.mjs',
        cwd: integrated ? process.env.PINLER_TEST_API_DIR || '../api' : undefined,
        url: integrated ? 'http://127.0.0.1:14310/health' : 'http://127.0.0.1:14310/ready',
        env: {
          PINLER_TEST_KEY: tokenKey,
          PINLER_CREDENTIALS_SECRET: randomBytes(32).toString('base64url'),
          PINLER_METERED_RUN_LIMITS: JSON.stringify({ '*': 0, siresearch: 4, marketindex: 2 }),
          SERPAPI_KEY: '',
          PINLER_GOOGLE_CONNECTIONS: '',
          PINLER_GOOGLE_OAUTH_CLIENT_ID: integrated ? 'local-google-client' : '',
          PINLER_GOOGLE_OAUTH_CLIENT_SECRET: integrated ? 'local-google-secret' : '',
          PINLER_GOOGLE_REDIRECT_URI: 'http://localhost:14311/oauth/google/callback',
          PINLER_API_KEYS: JSON.stringify({
            test: tokenKey, separate: secondToken, reportstest: reportsToken, packstest: packsToken,
            agencytest: agencyToken, agencyclient: clientToken, googletest: googleToken, keywords: keywordsToken, siresearch: siToken, marketindex: marketToken,
            mentions: mentionsToken,
          }),
          PINLER_REPORT_DEFINITIONS: integrated ? 'test/fixtures/source-availability-report.json' : '',
          PINLER_LISTING_FETCH_ORIGIN: integrated ? pitchPages : '',
          PINLER_API_HOST: '127.0.0.1',
          PINLER_API_PORT: '14310',
          PINLER_DATA_DIR: 'memory://',
          DATABASE_URL: '',
          PINLER_DB_DRIVER: '',
          PINLER_PROVIDER_MODULES: integrated ? ['rank-evidence.cjs', 'metered-sample.cjs', 'news-sample.cjs',
            'video-sample.cjs']
            .map((name) => resolve(__dirname, 'tests/fixtures', name)).join(',') : ''
        },
        reuseExistingServer: false
      },
      {
        command: 'node node_modules/next/dist/bin/next start -p 14311',
        url: 'http://localhost:14311',
        env: {
          PINLER_API_URL: 'http://127.0.0.1:14310/v1',
          PINLER_CHAT_MODELS: integrated
            ? '{}'
            : JSON.stringify({
                [createHash('sha256').update(tokenKey).digest('hex')]: {
                  origin: 'http://127.0.0.1:14310',
                  model: 'fixture-router'
                }
              }),
          PINLER_WEB_SESSION_SECRET: randomBytes(32).toString('base64url'),
          PINLER_PUBLIC_URL: 'http://localhost:14311'
        },
        reuseExistingServer: false
      },
      ...(integrated ? [pitchPagesServer] : [])
    ]
  });
}
export default browserConfig(false);
