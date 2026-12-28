const { themes } = require('prism-react-renderer');
const { copyFile, mkdir } = require('node:fs/promises');
const path = require('node:path');

// `public` (the default) is what the docs hosts serve. `held` adds the pages of `held/` over it: built for review and
// checked like the rest, never served (scripts/build.mjs, scripts/compose-edition.mjs).
const edition = process.env.PINLER_DOCS_EDITION === 'held' ? 'held' : 'public';
const isHeld = edition === 'held';

module.exports = {
  title: 'Ever Pinler Docs',
  tagline: 'Research search rankings, site health and AI visibility',
  url: 'https://docs.pinler.com',
  baseUrl: '/',
  favicon: 'img/pinler.svg',
  trailingSlash: true,
  onBrokenLinks: 'throw',
  onBrokenAnchors: 'throw',
  noIndex: isHeld,
  customFields: { edition },
  themes: [
    [
      '@easyops-cn/docusaurus-search-local',
      { hashed: true, docsRouteBasePath: '/', indexBlog: false, language: ['en'] }
    ]
  ],
  presets: [
    [
      'classic',
      {
        docs: {
          path: isHeld ? '.edition' : 'docs',
          routeBasePath: '/',
          sidebarPath: require.resolve(isHeld ? './held/sidebars.cjs' : './sidebars.cjs')
        },
        blog: false,
        theme: { customCss: require.resolve('./src/css/theme.css') },
        sitemap: { changefreq: 'weekly' }
      }
    ]
  ],
  plugins: [
    function apiReference() {
      return {
        name: 'pinler-api-reference',
        async postBuild({ outDir }) {
          await mkdir(outDir, { recursive: true });
          if (!isHeld) {
            await copyFile(path.resolve(__dirname, '../api/openapi.yaml'), path.join(outDir, 'openapi.yaml'));
            return;
          }
          // The document of the new server is JSON, which a YAML reader takes as it is.
          const contract = path.resolve(__dirname, '../../contracts/openapi/pinler-api.v1.json');
          await copyFile(contract, path.join(outDir, 'openapi.yaml'));
          await copyFile(contract, path.join(outDir, 'openapi.json'));
        }
      };
    },
    function agentSkill() {
      return {
        name: 'pinler-agent-skill',
        async postBuild({ outDir }) {
          const target = path.join(outDir, 'skills', 'pinler');
          await mkdir(target, { recursive: true });
          await copyFile(
            path.resolve(__dirname, '../../packages/agent-skill/skills/pinler/SKILL.md'),
            path.join(target, 'SKILL.md')
          );
        }
      };
    }
  ],
  themeConfig: {
    ...(isHeld && {
      announcementBar: { id: 'held-edition', content: 'Draft edition, not published', isCloseable: false }
    }),
    colorMode: { defaultMode: 'light', respectPrefersColorScheme: true },
    navbar: {
      title: 'Docs',
      logo: { alt: 'Ever Pinler', src: 'img/wordmark-light.svg', srcDark: 'img/wordmark-dark.svg' },
      items: [
        { href: 'https://pinler.com', label: 'Product', position: 'right' },
        { href: 'https://app.pinler.com', label: 'Open workspace', position: 'right' }
      ]
    },
    footer: {
      style: 'dark',
      links: [
        {
          title: 'Research',
          items: [
            { label: 'First project', to: '/first-project' },
            { label: 'Answer visibility', to: '/answer-visibility' },
            { label: 'Get alerts', to: '/alerts' }
          ]
        },
        {
          title: 'Integrations',
          items: [
            { label: 'API and MCP', to: '/api-and-mcp' },
            { label: 'Ever Works', to: '/ever-works' }
          ]
        },
        {
          title: 'Account',
          items: [
            { label: 'Start without an account', to: '/start-without-sign-up' },
            { label: 'Sign in', href: 'https://app.pinler.com/account/sign-in' },
            { label: 'Sign up', href: 'https://app.pinler.com/account/sign-in?mode=signup' },
            { label: 'Login with Ever ID', href: 'https://app.pinler.com/account/sign-in?provider=ever-id' }
          ]
        },
        {
          title: 'Ever',
          items: [
            { label: 'Ever Pinler', href: 'https://pinler.com' },
            { label: 'Ever Co.', href: 'https://ever.co' }
          ]
        }
      ]
    },
    prism: { theme: themes.github, darkTheme: themes.dracula }
  }
};
