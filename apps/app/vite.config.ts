// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { compose, type Feature } from '@ever-pinler/contract-feature';
import { listPages } from '@ever-pinler/shell/page-list';
import solid from '@solidjs/vite-plugin';
import tailwind from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';

const server = process.env.PINLER_WEB_SERVER ?? 'http://127.0.0.1:24411';

const layerOrder = readFileSync(fileURLToPath(import.meta.resolve('@ever-pinler/kit-ui/layers.css')), 'utf8')
  .replace(/\/\*.*\*\//g, '')
  .trim();

/** The first stylesheet to load fixes the order of the layers, and that may be the one of any part of the app. */
function layersFirst(): Plugin {
  return {
    name: 'layers-first',
    enforce: 'pre',
    transform: {
      filter: { id: /\.css$/ },
      handler: (code) => `${layerOrder}\n${code}`,
    },
  };
}

// Node itself reads the file while the app is built. Imported above, it would bring every screen into this one.
async function readFeatures(mode: string): Promise<readonly Feature[]> {
  const file = new URL('./src/features.ts', import.meta.url).href;
  const { features, readTestFeatures } = (await import(file)) as typeof import('./src/features.ts');
  return mode === 'fixture' ? readTestFeatures() : features;
}

/** Writes `pages.json` beside the app, so the server knows which addresses exist and who may open them. */
function pageList(mode: string): Plugin {
  return {
    name: 'page-list',
    apply: 'build',
    async generateBundle() {
      const pages = listPages(compose(await readFeatures(mode)));
      const source = JSON.stringify(pages, null, 2);
      this.emitFile({ type: 'asset', fileName: 'pages.json', source });
    },
  };
}

// `--mode fixture` builds the app for the browser tests, with every place of the frame filled.
export default defineConfig(({ mode }) => ({
  plugins: [solid(), layersFirst(), tailwind(), pageList(mode)],
  build: {
    target: 'baseline-widely-available',
    outDir: mode === 'fixture' ? 'dist-fixture' : 'dist',
  },
  server: { host: '127.0.0.1', port: 4313, proxy: { '/api': server } },
}));
