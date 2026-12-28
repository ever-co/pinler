// SPDX-License-Identifier: Apache-2.0
// Writes the reference pages of the held edition from the API document of the server
// (`contracts/openapi/pinler-api.v1.json`) and the rule book of the site audit
// (`crates/plugins/audit-rules-core/src/book.rs`). The pages are committed; the docs tests fail when they differ from a
// fresh run.
//
//   node scripts/generate-reference.mjs           writes the pages
//   node scripts/generate-reference.mjs --check   fails when a committed page differs
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const CONTRACT = join(app, '..', '..', 'contracts', 'openapi', 'pinler-api.v1.json');
const METHODS = ['get', 'put', 'post', 'patch', 'delete'];
const NOTICE = '{/* Written by scripts/generate-reference.mjs from contracts/openapi/pinler-api.v1.json. Do not edit. */}';

/** Text for a table cell of a page that MDX reads. */
export function cell(text) {
  return String(text ?? '')
    .replaceAll('\r\n', ' ')
    .replaceAll('\n', ' ')
    .replaceAll('|', '\\|')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('{', '&#123;')
    .replaceAll('}', '&#125;')
    .trim();
}

/** Every operation of the document, in the order of its paths, with its method, path and tag. */
export function operationsOf(document) {
  return Object.entries(document.paths).flatMap(([path, item]) =>
    METHODS.filter((method) => item[method]).map((method) => ({
      method: method.toUpperCase(),
      path,
      tag: item[method].tags?.[0] ?? 'Other',
      operation: item[method]
    }))
  );
}

function grouped(entries, tags) {
  const order = tags.map((tag) => tag.name);
  const groups = new Map(order.map((name) => [name, []]));
  for (const entry of entries) {
    if (!groups.has(entry.tag)) groups.set(entry.tag, []);
    groups.get(entry.tag).push(entry);
  }
  return [...groups].filter(([, members]) => members.length > 0);
}

/** What a tool does to the data: from its marks, else from the method of its operation. */
function effectOf(method, hints) {
  const readOnly = hints?.read_only ?? method === 'GET';
  if (readOnly) return 'reads';
  const destructive = hints?.destructive ?? method === 'DELETE';
  return destructive ? 'removes or replaces' : 'changes';
}

const KEYS = { read: 'read-only or research', research: 'research' };
const AUDIENCES = { members: 'members', owners: 'owners', operators: 'the operator' };

/** Who may call it: anyone when it needs no credential, else the audience of its rule. */
function audienceOf(access) {
  if (access?.credential === 'none') return 'anyone';
  return AUDIENCES[access?.audience ?? 'members'];
}

function keyOf(access) {
  if (!access?.integration_access) return 'none';
  return KEYS[access.integration_access] ?? access.integration_access;
}

export function toolsPage(document) {
  const tools = operationsOf(document).filter(({ operation }) => operation['x-pinler-tool']?.name);
  const lines = [
    '---',
    'title: Agent tools',
    'description: Every agent tool of the tool server, what it does to your data and which key may call it.',
    '---',
    '',
    NOTICE,
    '',
    `The tool server offers ${tools.length} tools. An agent sees only the tools its credential may call, in the modules`,
    'its workspace has switched on. Each tool calls one operation of the [API](./api.md) with the same credential, so',
    'the permissions, limits and answers are those of the API.',
    '',
    '- **Effect**: `reads` changes nothing; `changes` writes data; `removes or replaces` can lose data.',
    '- **Key**: the access an integration key needs to call the tool. `none` means a signed-in person or an operator',
    '  key only.',
    '- **For**: who in a workspace may call it.'
  ];
  for (const [tag, members] of grouped(tools, document.tags ?? [])) {
    lines.push('', `## ${tag}`, '', '| Tool | What it does | Effect | Key | For | Operation |', '| --- | --- | --- | --- | --- | --- |');
    for (const { method, path, operation } of members) {
      const tool = operation['x-pinler-tool'];
      const access = operation['x-pinler-policy']?.access;
      const description = tool.description ?? operation.summary;
      const row = [
        `\`${tool.name}\``,
        cell(description),
        effectOf(method, tool.hints),
        keyOf(access),
        audienceOf(access),
        `\`${operation.operationId}\``
      ];
      lines.push(`| ${row.join(' | ')} |`);
    }
  }
  return lines.join('\n') + '\n';
}

/** Who may send the request: from the security of the operation. */
function credentialOf(operation) {
  const schemes = (operation.security ?? []).flatMap((entry) => Object.keys(entry));
  if (schemes.length === 0) return 'none';
  const words = { tenantBearer: 'key', browserCookie: 'browser', linkBearer: 'link' };
  return schemes.map((scheme) => words[scheme] ?? scheme).join(', ');
}

function toolOf(operation) {
  const name = operation['x-pinler-tool']?.name;
  return name ? `\`${name}\`` : 'none';
}

export function apiPage(document) {
  const operations = operationsOf(document);
  const lines = [
    '---',
    'title: API reference',
    'description: Every operation of the API with who may call it and its agent tool.',
    '---',
    '',
    NOTICE,
    '',
    `The API has ${operations.length} operations. The full document, with every value and every answer, is at`,
    '[`/openapi.yaml`](pathname:///openapi.yaml) and on your server at `/openapi.yaml` and `/openapi.json`. See',
    '[Use the API and MCP](../api-and-mcp.md) for credentials and errors.',
    '',
    '- **Credential**: `key` is a key of the workspace sent as a bearer credential, `browser` the session of the web',
    '  app, `link` the token of a shared link. `none`: the request needs no key; the operations of signing in read',
    '  the session of the browser on their own where they need one.',
    '- **Key**: the access an integration key needs. `none` means an integration key may not call it.',
    '- **For**: who in a workspace may call it.',
    '- **Tool**: the agent tool that calls it.'
  ];
  const tags = document.tags ?? [];
  for (const [tag, members] of grouped(operations, tags)) {
    const about = tags.find((one) => one.name === tag)?.description;
    lines.push('', `## ${tag}`, '');
    if (about) lines.push(cell(about), '');
    lines.push('| Operation | What it does | Credential | Key | For | Tool |', '| --- | --- | --- | --- | --- | --- |');
    for (const { method, path, operation } of members) {
      const access = operation['x-pinler-policy']?.access;
      const row = [
        `\`${method} ${path}\``,
        cell(operation.summary),
        credentialOf(operation),
        keyOf(access),
        audienceOf(access),
        toolOf(operation)
      ];
      lines.push(`| ${row.join(' | ')} |`);
    }
  }
  return lines.join('\n') + '\n';
}

const RULE = /^\s+([A-Z][A-Z_0-9]*):\s*"([a-z0-9-]+)",\s*(\w+),\s*(\w+),\s*(\w+),\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)";/gm;
const RULE_START = /^\s+[A-Z][A-Z_0-9]*:\s*"[a-z0-9-]+",/gm;
const rustText = (literal) => literal.replaceAll('\\"', '"').replaceAll('\\\\', '\\');

/** The rules of the core rules plugin, from the one list `rules!` in its book. Fails when a rule is not understood. */
export function rulesOf(book) {
  const block = /^rules! \{([\s\S]*?)^\}/m.exec(book)?.[1] ?? '';
  const rules = [...block.matchAll(RULE)].map((match) => ({
    id: match[2],
    group: match[3],
    severity: match[4],
    reach: match[5],
    title: rustText(match[6]),
    fix: rustText(match[8])
  }));
  const written = block.match(RULE_START)?.length ?? 0;
  if (rules.length !== written || written === 0) {
    throw new Error(`the rule book holds ${written} rules and ${rules.length} were understood`);
  }
  return rules;
}

/** The labels the audit screens give the groups, in their order: `'group.<name>': '<label>'`. */
export function groupLabelsOf(texts) {
  return [...texts.matchAll(/'group\.([a-z]+)':\s*'([^']+)'/g)].map((match) => ({ key: match[1], label: match[2] }));
}

export function rulesPage(rules, labels) {
  const lines = [
    '---',
    'title: Site audit rules',
    'description: Every rule of the site audit, what it finds and how to fix it.',
    '---',
    '',
    NOTICE_RULES,
    '',
    `The [site audit](../site-audits.md) checks every page against ${rules.length} rules. A rule that looks at one page`,
    'runs as soon as the page is read; a rule that compares pages runs once the crawl is over. The audit shows each',
    'issue with what was found, why it matters and what to do.',
    '',
    '- **Severity**: an error or a warning lowers the health of the site; a notice does not.',
    '- **Looks at**: one page, or the whole site.'
  ];
  for (const { key, label } of labels) {
    const members = rules.filter((rule) => rule.group.toLowerCase() === key);
    if (members.length === 0) continue;
    lines.push('', `## ${label}`, '', '| Rule | Severity | Looks at | Finds | How to fix |', '| --- | --- | --- | --- | --- |');
    for (const rule of members) {
      const reach = rule.reach === 'Site' ? 'the site' : 'one page';
      const row = [`\`${rule.id}\``, rule.severity.toLowerCase(), reach, cell(rule.title), cell(rule.fix)];
      lines.push(`| ${row.join(' | ')} |`);
    }
  }
  const grouped = new Set(labels.map((one) => one.key));
  const lost = rules.filter((rule) => !grouped.has(rule.group.toLowerCase()));
  if (lost.length > 0) throw new Error(`no screen label for the group of ${lost.map((rule) => rule.id).join(', ')}`);
  return lines.join('\n') + '\n';
}

const ROOT = join(app, '..', '..');
const RULE_BOOK = join(ROOT, 'crates', 'plugins', 'audit-rules-core', 'src', 'book.rs');
const AUDIT_TEXTS = join(ROOT, 'packages', 'features', 'audits', 'src', 'texts', 'en.ts');
const NOTICE_RULES =
  '{/* Written by scripts/generate-reference.mjs from crates/plugins/audit-rules-core/src/book.rs. Do not edit. */}';

export function referencePages(document) {
  const rules = rulesOf(readFileSync(RULE_BOOK, 'utf8'));
  const labels = groupLabelsOf(readFileSync(AUDIT_TEXTS, 'utf8'));
  return {
    'reference/api.md': apiPage(document),
    'reference/audit-rules.md': rulesPage(rules, labels),
    'reference/tools.md': toolsPage(document)
  };
}

const readContract = () => JSON.parse(readFileSync(CONTRACT, 'utf8'));

function differing(pages, folder) {
  return Object.entries(pages)
    .filter(([name, text]) => {
      const file = join(folder, name);
      return !existsSync(file) || readFileSync(file, 'utf8').replaceAll('\r\n', '\n') !== text;
    })
    .map(([name]) => name);
}

export function staleReferencePages(folder = join(app, 'held')) {
  return differing(referencePages(readContract()), folder);
}

function write(folder) {
  for (const [name, text] of Object.entries(referencePages(readContract()))) {
    mkdirSync(dirname(join(folder, name)), { recursive: true });
    writeFileSync(join(folder, name), text);
    console.log(`generate-reference: wrote ${relative(process.cwd(), join(folder, name))}`);
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  if (process.argv.includes('--check')) {
    const stale = staleReferencePages();
    for (const name of stale) console.error(`held/${name} differs from a fresh run: node scripts/generate-reference.mjs`);
    process.exitCode = stale.length > 0 ? 1 : 0;
  } else {
    write(join(app, 'held'));
  }
}
