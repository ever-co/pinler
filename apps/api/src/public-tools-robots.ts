// robots.txt tools: parse and check a file, test URLs per crawler, and generate a file.
// Parsing and matching follow RFC 9309 and the longest-match rules that major search crawlers publish.
// Kept in step with the website copy (app/tools/lib/robots.mjs in ever-pinler-website): same rules, same messages.

export type RobotsRuleType = 'allow' | 'disallow';
export type RobotsIssueSeverity = 'error' | 'warning';
export type RobotsRule = { type: RobotsRuleType; path: string; line: number };
export type RobotsGroup = { userAgents: string[]; rules: RobotsRule[]; crawlDelay?: number; line: number };
export type RobotsIssue = { line: number; severity: RobotsIssueSeverity; message: string };
export type RobotsSitemap = { url: string; line: number };
export type ParsedRobots = { groups: RobotsGroup[]; sitemaps: RobotsSitemap[]; issues: RobotsIssue[] };
export type RobotsVerdict = { allowed: boolean; group: RobotsGroup | null; rule: RobotsRule | null };
export type CrawlerResult = { crawler: string; allowed: boolean; ruleText: string | null; line: number | null };
export type CrawlerMatrixRow = { path: string; results: CrawlerResult[] };
export type RobotsGroupConfig = {
  userAgents: readonly string[];
  allow?: readonly string[];
  disallow?: readonly string[];
  crawlDelay?: number | string | null;
};
export type RobotsConfig = { groups: readonly RobotsGroupConfig[]; sitemaps?: readonly string[] };
export type RobotsTemplate = RobotsConfig & { label: string; description: string };
export type RobotsTemplateKey = 'allowAll' | 'blockAll' | 'wordpress' | 'store' | 'blockAiTraining';
export type RobotsReportInput = { text: string; paths?: string[]; crawlers?: string[] };
export type RobotsReport = ParsedRobots & { text: string; matrix: CrawlerMatrixRow[] };

type ParserState = ParsedRobots & { group: RobotsGroup | null; collectingAgents: boolean };
type FieldHandler = (parser: ParserState, value: string, line: number) => void;
type GroupSelection = { key: string; group: RobotsGroup | null };
type CompiledPattern ={ length: number; anchored: boolean; parts: string[] };
type SourceLine = { text: string; textBytes: number; separatorBytes: number };

const MAX_READ_BYTES = 500 * 1024;
const ROBOTS_PATH = '/robots.txt';
const ORIGIN_PATTERN = /^(?:[a-z][a-z0-9+.-]*:)?\/\/[^/?]*|^[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}(?::\d+)?(?=[/?])/i;
const RAW_URL_CHARACTERS = /[\s"<>\\^`{|}\u007F-\u{10FFFF}]/gu;
const MAX_SUGGESTION_DISTANCE = 2;
const DEFAULT_PATHS: readonly string[] = ['/'];
const encoder = new TextEncoder();
const compiledPatterns = new WeakMap<RobotsRule, CompiledPattern>();

const KNOWN_FIELDS = new Map<string, string>([
  ['user-agent', 'User-agent'],
  ['allow', 'Allow'],
  ['disallow', 'Disallow'],
  ['sitemap', 'Sitemap'],
  ['crawl-delay', 'Crawl-delay']
]);

const IGNORED_FIELDS = new Map<string, string>([
  ['host', 'Major crawlers ignore Host. Set your main domain with redirects and canonical links instead.'],
  ['noindex', 'Major crawlers ignore Noindex in robots.txt. Use a noindex meta tag or an X-Robots-Tag header instead.']
]);

const RULE_LABELS: Record<RobotsRuleType, string> = { allow: 'Allow', disallow: 'Disallow' };

// RFC 9309 matches a group by the crawler's exact product token. Google documents that its image,
// news and video crawlers obey the Googlebot groups when no group names them.
const FALLBACK_TOKENS = new Map<string, string>([
  ['googlebot-image', 'googlebot'],
  ['googlebot-news', 'googlebot'],
  ['googlebot-video', 'googlebot']
]);

const FIELD_HANDLERS = new Map<string, FieldHandler>([
  ['user-agent', handleUserAgent],
  ['allow', (parser, value, line) => handleRule(parser, 'allow', value, line)],
  ['disallow', (parser, value, line) => handleRule(parser, 'disallow', value, line)],
  ['sitemap', handleSitemap],
  ['crawl-delay', handleCrawlDelay]
]);

/** Public crawler tokens shown in the test matrix. EverPinler is our own crawler. */
export const defaultCrawlers: readonly string[] = Object.freeze([
  'Googlebot',
  'Googlebot-Image',
  'Bingbot',
  'DuckDuckBot',
  'Applebot',
  'GPTBot',
  'OAI-SearchBot',
  'ChatGPT-User',
  'ClaudeBot',
  'Claude-SearchBot',
  'PerplexityBot',
  'Google-Extended',
  'CCBot',
  'EverPinler'
]);

/** Parses a robots.txt file and lists every problem found, with its line number. */
export function parseRobots(text: string): ParsedRobots {
  const parser: ParserState = { groups: [], sitemaps: [], issues: [], group: null, collectingAgents: false };
  const source = String(text ?? '').replace(/^﻿/, '');
  readLines(parser, splitLines(source));
  return { groups: parser.groups, sitemaps: parser.sitemaps, issues: parser.issues };
}

function splitLines(source: string): SourceLine[] {
  const parts = source.split(/(\r\n|\r|\n)/);
  const lines: SourceLine[] = [];
  for (let index = 0; index < parts.length; index += 2) {
    const text = parts[index];
    const separator = parts[index + 1] ?? '';
    lines.push({ text, textBytes: encoder.encode(text).length, separatorBytes: separator.length });
  }
  return lines;
}

// Crawlers read only the first 500 KiB, so a line that crosses the limit and every line after it are ignored.
function readLines(parser: ParserState, lines: SourceLine[]): void {
  let bytesRead = 0;
  for (const [index, line] of lines.entries()) {
    const lineNumber = index + 1;
    const lineEnd = bytesRead + line.textBytes;
    if (lineEnd > MAX_READ_BYTES) {
      const message = 'The file is over 500 KiB. Crawlers stop reading here and ignore the rest. Shorten the file.';
      addIssue(parser, lineNumber, 'warning', message);
      return;
    }
    bytesRead = lineEnd + line.separatorBytes;
    parseLine(parser, line.text, lineNumber);
  }
}

function parseLine(parser: ParserState, rawLine: string, lineNumber: number): void {
  const content = stripComment(rawLine).trim();
  if (content === '') return;
  const separatorIndex = content.indexOf(':');
  if (separatorIndex === -1) {
    addIssue(parser, lineNumber, 'error', 'This line has no colon. Write it as Field: value, like Disallow: /private/.');
    return;
  }
  const field = content.slice(0, separatorIndex).trim().toLowerCase();
  const value = content.slice(separatorIndex + 1).trim();
  // RFC 9309: User-agent lines share one group until its first Allow or Disallow line.
  // Sitemap, Crawl-delay and unknown lines between them do not start a new group.
  if (isRuleField(field)) parser.collectingAgents = false;
  const handler = FIELD_HANDLERS.get(field);
  if (handler === undefined) {
    handleOtherField(parser, field, lineNumber);
    return;
  }
  handler(parser, value, lineNumber);
}

function isRuleField(field: string): boolean {
  return field === 'allow' || field === 'disallow';
}

function stripComment(line: string): string {
  const commentStart = line.indexOf('#');
  if (commentStart === -1) return line;
  return line.slice(0, commentStart);
}

function addIssue(parser: ParserState, line: number, severity: RobotsIssueSeverity, message: string): void {
  parser.issues.push({ line, severity, message });
}

function handleUserAgent(parser: ParserState, value: string, line: number): void {
  if (value === '') {
    addIssue(parser, line, 'error', 'User-agent needs a crawler name. Use * to match every crawler.');
    return;
  }
  checkAgentName(parser, value, line);
  const currentGroup = parser.group;
  const joinsCurrentGroup = parser.collectingAgents && currentGroup !== null;
  if (joinsCurrentGroup) {
    currentGroup.userAgents.push(value);
    return;
  }
  const group: RobotsGroup = { userAgents: [value], rules: [], line };
  parser.groups.push(group);
  parser.group = group;
  parser.collectingAgents = true;
}

function checkAgentName(parser: ParserState, value: string, line: number): void {
  if (isWildcardAgent(value)) return;
  const token = extractToken(value);
  if (token === value) return;
  if (token === '') {
    addIssue(parser, line, 'warning', 'Crawlers cannot read this name. Use only letters, hyphens and underscores.');
    return;
  }
  addIssue(parser, line, 'warning', `Crawlers read this name as "${token}". Use only letters, hyphens and underscores.`);
}

function handleRule(parser: ParserState, type: RobotsRuleType, value: string, line: number): void {
  const group = parser.group;
  if (group === null) {
    const label = RULE_LABELS[type];
    const message = `${label} comes before any User-agent line, so crawlers ignore it. Add a User-agent line above it.`;
    addIssue(parser, line, 'error', message);
    return;
  }
  // An empty value matches nothing: "Disallow:" with no path allows everything.
  if (value === '') return;
  if (!startsLikePath(value)) {
    addIssue(parser, line, 'warning', 'Start the path with / or *. Without it, crawlers may never match this rule.');
  }
  group.rules.push({ type, path: value, line });
}

function startsLikePath(value: string): boolean {
  return value.startsWith('/') || value.startsWith('*');
}

function handleSitemap(parser: ParserState, value: string, line: number): void {
  if (!isAbsoluteHttpUrl(value)) {
    addIssue(parser, line, 'error', 'Sitemap needs a full URL, like https://example.com/sitemap.xml.');
    return;
  }
  parser.sitemaps.push({ url: value, line });
}

function isAbsoluteHttpUrl(value: string): boolean {
  try {
    const url = new URL(value);
    return url.protocol === 'https:' || url.protocol === 'http:';
  } catch {
    return false;
  }
}

function handleCrawlDelay(parser: ParserState, value: string, line: number): void {
  const group = parser.group;
  if (group === null) {
    const message = 'Crawl-delay comes before any User-agent line, so crawlers ignore it. Move it into a group.';
    addIssue(parser, line, 'warning', message);
    return;
  }
  if (!/^\d+(?:\.\d+)?$/.test(value)) {
    addIssue(parser, line, 'error', 'Crawl-delay must be a number of seconds, like 10.');
    return;
  }
  group.crawlDelay = Number(value);
}

function handleOtherField(parser: ParserState, field: string, line: number): void {
  const ignoredMessage = IGNORED_FIELDS.get(field);
  if (ignoredMessage !== undefined) {
    addIssue(parser, line, 'warning', ignoredMessage);
    return;
  }
  const suggestion = suggestField(field);
  if (suggestion === null) {
    addIssue(parser, line, 'warning', 'Unknown field. Crawlers ignore this line.');
    return;
  }
  addIssue(parser, line, 'warning', `Unknown field. Did you mean ${suggestion}?`);
}

function suggestField(field: string): string | null {
  let best: string | null = null;
  let bestDistance = MAX_SUGGESTION_DISTANCE + 1;
  for (const [key, label] of KNOWN_FIELDS) {
    const distance = editDistance(field, key);
    if (distance < bestDistance) {
      best = label;
      bestDistance = distance;
    }
  }
  return best;
}

function editDistance(first: string, second: string): number {
  let previous = Array.from({ length: second.length + 1 }, (_, index) => index);
  for (let row = 1; row <= first.length; row += 1) {
    const current = [row];
    for (let column = 1; column <= second.length; column += 1) {
      const substitutionCost = Number(first[row - 1] !== second[column - 1]);
      const substitution = previous[column - 1] + substitutionCost;
      const insertion = current[column - 1] + 1;
      const deletion = previous[column] + 1;
      current.push(Math.min(substitution, insertion, deletion));
    }
    previous = current;
  }
  return previous[second.length];
}

/**
 * Says whether a crawler may fetch a URL or path, and which group and rule decided it.
 * Merged groups (several groups for the same crawler) come back as one combined group.
 * userAgent is the crawler product token, like "Googlebot-Image"; urlOrPath is a full URL or a path with its query.
 */
export function isAllowed(parsed: ParsedRobots, userAgent: string, urlOrPath: string): RobotsVerdict {
  const { group } = selectGroup(parsed?.groups ?? [], userAgent);
  return verdictFor(group, urlOrPath);
}

function verdictFor(group: RobotsGroup | null, urlOrPath: string): RobotsVerdict {
  const target = toMatchTarget(urlOrPath);
  if (isRobotsFile(target)) return { allowed: true, group, rule: null };
  if (group === null) return { allowed: true, group: null, rule: null };
  const rule = findDecidingRule(group.rules, normalizeForMatch(target));
  if (rule === null) return { allowed: true, group, rule: null };
  return { allowed: rule.type === 'allow', group, rule };
}

// key names what decided the choice (a crawler name, "*" or nothing), so crawlers that obey the
// same groups share one merged group.
function selectGroup(groups: RobotsGroup[], userAgent: string): GroupSelection {
  const crawlerToken = extractToken(String(userAgent ?? '')).toLowerCase();
  for (const token of tokensToTry(crawlerToken)) {
    const namedGroups = groups.filter((group) => namesToken(group, token));
    if (namedGroups.length > 0) return { key: token, group: mergeGroups(namedGroups) };
  }
  const wildcardGroups = groups.filter((group) => group.userAgents.some(isWildcardAgent));
  if (wildcardGroups.length > 0) return { key: '*', group: mergeGroups(wildcardGroups) };
  return { key: '', group: null };
}

function tokensToTry(crawlerToken: string): string[] {
  if (crawlerToken === '') return [];
  const fallback = FALLBACK_TOKENS.get(crawlerToken);
  if (fallback === undefined) return [crawlerToken];
  return [crawlerToken, fallback];
}

function namesToken(group: RobotsGroup, token: string): boolean {
  return group.userAgents.some((agent) => extractToken(agent).toLowerCase() === token);
}

function extractToken(value: string): string {
  const match = /^[A-Za-z_-]+/.exec(value.trim());
  if (match === null) return '';
  return match[0];
}

function isWildcardAgent(value: string): boolean {
  return value.trim() === '*';
}

function mergeGroups(groups: RobotsGroup[]): RobotsGroup {
  if (groups.length === 1) return groups[0];
  const merged: RobotsGroup = {
    userAgents: groups.flatMap((group) => group.userAgents),
    rules: groups.flatMap((group) => group.rules),
    line: groups[0].line
  };
  const delayGroup = groups.find((group) => group.crawlDelay !== undefined);
  if (delayGroup !== undefined) merged.crawlDelay = delayGroup.crawlDelay;
  return merged;
}

// The path and query a crawler requests: "https://example.com/cart?x#top" and "example.com/cart?x"
// both test "/cart?x". A first segment counts as a host only when it has a dot and a path or query follows.
function toMatchTarget(urlOrPath: string): string {
  const input = String(urlOrPath ?? '').trim();
  const fragmentStart = input.indexOf('#');
  let target = input;
  if (fragmentStart !== -1) target = input.slice(0, fragmentStart);
  target = target.replace(ORIGIN_PATTERN, '');
  if (target.startsWith('/')) return target;
  return `/${target}`;
}

function isRobotsFile(target: string): boolean {
  const queryStart = target.indexOf('?');
  if (queryStart === -1) return target === ROBOTS_PATH;
  return target.slice(0, queryStart) === ROBOTS_PATH;
}

// Longest pattern wins. On a tie in length, Allow wins.
function findDecidingRule(rules: RobotsRule[], target: string): RobotsRule | null {
  let best: RobotsRule | null = null;
  let bestLength = -1;
  for (const rule of rules) {
    const pattern = compiledPattern(rule);
    if (pattern.length === 0) continue;
    if (!patternMatches(pattern, target)) continue;
    const isLonger = pattern.length > bestLength;
    const winsTie = pattern.length === bestLength && rule.type === 'allow';
    if (isLonger || winsTie) {
      best = rule;
      bestLength = pattern.length;
    }
  }
  return best;
}

// A rule is compiled once, however many paths and crawlers it is tested against.
function compiledPattern(rule: RobotsRule): CompiledPattern {
  const cached = compiledPatterns.get(rule);
  if (cached !== undefined) return cached;
  const pattern = normalizeForMatch(rule.path ?? '');
  const anchored = pattern.endsWith('$');
  let body = pattern;
  if (anchored) body = pattern.slice(0, -1);
  const compiled = { length: pattern.length, anchored, parts: body.split('*') };
  compiledPatterns.set(rule, compiled);
  return compiled;
}

// Both sides are compared in the same form: characters a URL never carries as they are (spaces,
// quotes, non-ASCII) percent-encoded, escapes of unreserved characters decoded, and the remaining
// escapes in upper case.
function normalizeForMatch(value: string): string {
  const encoded = value.replace(RAW_URL_CHARACTERS, percentEncode);
  return encoded.replace(/%([0-9a-fA-F]{2})/g, normalizeEscape);
}

function percentEncode(char: string): string {
  let escaped = '';
  for (const byte of encoder.encode(char)) {
    escaped += `%${byte.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return escaped;
}

function normalizeEscape(_escape: string, hex: string): string {
  const char = String.fromCharCode(Number.parseInt(hex, 16));
  if (/^[A-Za-z0-9\-._~]$/.test(char)) return char;
  return `%${hex.toUpperCase()}`;
}

// "*" matches any run of characters and a final "$" anchors the end. The parts between stars
// are found left to right, each at its first place, so one pass over the path decides the match.
function patternMatches(pattern: CompiledPattern, target: string): boolean {
  const { parts, anchored } = pattern;
  const first = parts[0];
  if (!target.startsWith(first)) return false;
  if (parts.length === 1) return !anchored || target.length === first.length;
  let position = first.length;
  for (const part of parts.slice(1, -1)) {
    const found = target.indexOf(part, position);
    if (found === -1) return false;
    position = found + part.length;
  }
  const last = parts[parts.length - 1];
  if (!anchored) return target.indexOf(last, position) !== -1;
  const lastStart = target.length - last.length;
  return lastStart >= position && target.endsWith(last);
}

/**
 * Tests every path against every crawler.
 * ruleText is the deciding rule as written, like "Disallow: /cart", or null when no rule matched (allowed).
 */
export function crawlerMatrix(
  parsed: ParsedRobots,
  paths: readonly string[],
  crawlers: readonly string[] = defaultCrawlers
): CrawlerMatrixRow[] {
  const cleanPaths = cleanEntries(paths);
  const selections = selectionsByCrawler(parsed?.groups ?? [], crawlers);
  const verdicts = new Map<string, RobotsVerdict>();
  return cleanPaths.map((path) => ({
    path,
    results: crawlers.map((crawler) => crawlerResult(crawler, cachedVerdict(verdicts, selections.get(crawler)!, path)))
  }));
}

function selectionsByCrawler(groups: RobotsGroup[], crawlers: readonly string[]): Map<string, GroupSelection> {
  const byKey = new Map<string, GroupSelection>();
  const byCrawler = new Map<string, GroupSelection>();
  for (const crawler of crawlers) {
    const selection = selectGroup(groups, crawler);
    if (!byKey.has(selection.key)) byKey.set(selection.key, selection);
    byCrawler.set(crawler, byKey.get(selection.key)!);
  }
  return byCrawler;
}

function cachedVerdict(verdicts: Map<string, RobotsVerdict>, selection: GroupSelection, path: string): RobotsVerdict {
  const key = `${selection.key} ${path}`;
  const cached = verdicts.get(key);
  if (cached !== undefined) return cached;
  const verdict = verdictFor(selection.group, path);
  verdicts.set(key, verdict);
  return verdict;
}

function cleanEntries(list: readonly string[] | undefined): string[] {
  const entries = list ?? [];
  return entries.map((entry) => String(entry ?? '').trim()).filter((entry) => entry !== '');
}

function crawlerResult(crawler: string, verdict: RobotsVerdict): CrawlerResult {
  return { crawler, allowed: verdict.allowed, ruleText: describeRule(verdict.rule), line: ruleLine(verdict.rule) };
}

function describeRule(rule: RobotsRule | null): string | null {
  if (rule === null) return null;
  return `${RULE_LABELS[rule.type]}: ${rule.path}`;
}

function ruleLine(rule: RobotsRule | null): number | null {
  if (rule === null) return null;
  return rule.line ?? null;
}

/**
 * Parses a robots.txt file and tests it in one call.
 * paths default to ["/"] and crawlers to defaultCrawlers when missing or blank.
 */
export function robotsReport(input: RobotsReportInput): RobotsReport {
  const text = String(input.text ?? '');
  const parsed = parseRobots(text);
  const paths = withDefault(cleanEntries(input.paths), DEFAULT_PATHS);
  const crawlers = withDefault(cleanEntries(input.crawlers), defaultCrawlers);
  const matrix = crawlerMatrix(parsed, paths, crawlers);
  return { text, groups: parsed.groups, sitemaps: parsed.sitemaps, issues: parsed.issues, matrix };
}

function withDefault(entries: string[], fallback: readonly string[]): readonly string[] {
  if (entries.length === 0) return fallback;
  return entries;
}

/**
 * Writes a robots.txt file: one block per group, a blank line between blocks, sitemaps last.
 * A group with no rules gets "Disallow:" so it stays a separate group that allows everything.
 */
export function generateRobots(config: RobotsConfig): string {
  const blocks: string[] = [];
  for (const group of config?.groups ?? []) {
    const block = formatGroup(group);
    if (block !== '') blocks.push(block);
  }
  const sitemapLines = cleanList(config?.sitemaps).map((url) => `Sitemap: ${url}`);
  if (sitemapLines.length > 0) blocks.push(sitemapLines.join('\n'));
  if (blocks.length === 0) return '';
  return `${blocks.join('\n\n')}\n`;
}

function formatGroup(group: RobotsGroupConfig): string {
  const agents = cleanList(group?.userAgents);
  if (agents.length === 0) return '';
  const disallowLines = cleanList(group.disallow).map((path) => `Disallow: ${path}`);
  const allowLines = cleanList(group.allow).map((path) => `Allow: ${path}`);
  const ruleLines = [...disallowLines, ...allowLines];
  if (ruleLines.length === 0) ruleLines.push('Disallow:');
  const lines = [...agents.map((agent) => `User-agent: ${agent}`), ...ruleLines];
  const delayLine = formatCrawlDelay(group.crawlDelay);
  if (delayLine !== '') lines.push(delayLine);
  return lines.join('\n');
}

function cleanList(list: readonly unknown[] | undefined): string[] {
  if (!Array.isArray(list)) return [];
  return list.map(cleanValue).filter((value) => value !== '');
}

// Line breaks are flattened so a value can never start a new directive.
function cleanValue(value: unknown): string {
  return String(value ?? '')
    .replace(/[\r\n]+/g, ' ')
    .trim();
}

function formatCrawlDelay(value: number | string | null | undefined): string {
  const isAbsent = value === undefined || value === null;
  if (isAbsent) return '';
  if (String(value).trim() === '') return '';
  const seconds = Number(value);
  const isUsable = Number.isFinite(seconds) && seconds >= 0;
  if (!isUsable) return '';
  return `Crawl-delay: ${seconds}`;
}

function deepFreeze<T>(value: T): Readonly<T> {
  if (value === null || typeof value !== 'object') return value;
  for (const child of Object.values(value)) deepFreeze(child);
  return Object.freeze(value);
}

const templates: Record<RobotsTemplateKey, RobotsTemplate> = {
  allowAll: {
    label: 'Allow everything',
    description: 'Every crawler may read every page.',
    groups: [{ userAgents: ['*'], allow: [], disallow: [] }],
    sitemaps: []
  },
  blockAll: {
    label: 'Block everything',
    description: 'Asks every crawler to stay out. Use it on staging sites, never on a live site.',
    groups: [{ userAgents: ['*'], allow: [], disallow: ['/'] }],
    sitemaps: []
  },
  wordpress: {
    label: 'WordPress',
    description: 'Keeps crawlers out of the admin area but lets them load admin-ajax.php, which themes and plugins need.',
    groups: [{ userAgents: ['*'], allow: ['/wp-admin/admin-ajax.php'], disallow: ['/wp-admin/'] }],
    sitemaps: []
  },
  store: {
    label: 'Online store',
    description:
      'Keeps crawlers out of cart, checkout, account and search pages, and out of sorted or filtered copies of product lists.',
    groups: [
      {
        userAgents: ['*'],
        allow: [],
        disallow: ['/cart', '/checkout', '/account', '/search', '/*?*sort_by=', '/*?*sort=', '/*?*filter']
      }
    ],
    sitemaps: []
  },
  blockAiTraining: {
    label: 'Block AI training',
    description:
      'Asks GPTBot, CCBot and Google-Extended not to use your pages for AI training. Every other crawler keeps full access.',
    groups: [
      { userAgents: ['*'], allow: [], disallow: [] },
      { userAgents: ['GPTBot', 'CCBot', 'Google-Extended'], allow: [], disallow: ['/'] }
    ],
    sitemaps: []
  }
};

/** Starter configs for generateRobots. Frozen: copy one before editing it. */
export const robotsTemplates: Readonly<Record<RobotsTemplateKey, RobotsTemplate>> = deepFreeze(templates);
