// SPDX-License-Identifier: Apache-2.0
// The pure parts the page checks stand on: what a person types becomes an address (`publicTarget`), which failure
// sentence a person reads (`describeFailure`), which addresses the reader refuses (`pinnedAgent`), and which addresses a
// crawl of one site may read (`checkScope`).
import { built, checksFile, readerFiles } from './pages.mjs';
import { namedCases } from './common.mjs';

const fails = (text) => (_output, error) => error !== undefined && error.includes(text);
const gives = (href) => (output) => output === href;

function targetCases() {
  const host = 'salon.example';
  const pathOf = (length) => 'https://' + host + '/' + 'a'.repeat(length - ('https://' + host + '/').length);
  const accents = (count) => 'https://' + host + '/' + 'é'.repeat(count);
  const refused = 'Enter a public web address that starts with http:// or https://.';
  return [
    ['a bare host name', host, gives('https://salon.example/')],
    ['spaces around and a part after #', ' salon.example/guide#part ', gives('https://salon.example/guide')],
    ['tabs and line ends around', '\t\nsalon.example\n', gives('https://salon.example/')],
    ['http is kept', 'http://salon.example', gives('http://salon.example/')],
    ['a scheme in capitals', 'HTTPS://SALON.EXAMPLE/Guide', gives('https://salon.example/Guide')],
    ['the port of the scheme is dropped', 'https://salon.example:443/', gives('https://salon.example/')],
    ['another port is kept', 'salon.example:8080/a', gives('https://salon.example:8080/a')],
    ['ftp', 'ftp://salon.example/', fails(refused)],
    ['a user and password', 'https://user:secret@salon.example/', fails(refused)],
    ['a user alone', 'https://user@salon.example/', fails(refused)],
    ['mailto without slashes becomes a host with a bad port', 'mailto:ines@salon.example', fails(refused)],
    ['javascript', 'javascript:alert(1)', fails(refused)],
    ['an empty text', '', fails(refused)],
    ['spaces only', '   ', fails(refused)],
    ['a scheme alone', 'https://', fails(refused)],
    ['a host without a dot', 'localhost', fails('full host name')],
    ['a single word with a path', 'intranet/page', fails('full host name')],
    ['a loopback address is an address here', '127.0.0.1', gives('https://127.0.0.1/')],
    ['a whole number is read as an address', 'http://2130706433/', gives('http://127.0.0.1/')],
    ['an address in hexadecimal', 'http://0x7f.1/', gives('http://127.0.0.1/')],
    ['an IPv6 address', 'http://[::1]/', gives('http://[::1]/')],
    ['a host with accents becomes punycode', 'https://café.example/', gives('https://xn--caf-dma.example/')],
    ['a host in Japanese', 'https://例え.テスト/パス', gives('https://xn--r8jz45g.xn--zckzah/%E3%83%91%E3%82%B9')],
    ['a host with an emoji', 'https://😀.example/', gives('https://xn--e28h.example/')],
    ['a host with a final dot', 'salon.example./', gives('https://salon.example./')],
    ['four slashes', 'https:////salon.example/a', gives('https://salon.example/a')],
    ['a space in the path', 'salon.example/a b', gives('https://salon.example/a%20b')],
    ['an address of 2048 signs', pathOf(2048), (output) => output?.length === 2048],
    ['an address of 2049 signs', pathOf(2049), fails('longer than 2048 characters')],
    ['an accent counts as six signs: 337 of them fit', accents(337), (output) => output?.length === 2044],
    ['an accent counts as six signs: 338 do not', accents(338), fails('longer than 2048 characters')],
    ['the part after # counts toward the 2048 signs before it is dropped', pathOf(2048) + '#x', fails('longer than 2048 characters')],
    ['a part after # within the 2048 signs is dropped', pathOf(2000) + '#' + 'x'.repeat(47), (output) => output?.length === 2000],
  ];
}

function failureCases() {
  const networkCodes = ['ENOTFOUND', 'EAI_AGAIN', 'ECONNREFUSED', 'ECONNRESET', 'UND_ERR_CONNECT_TIMEOUT', 'UND_ERR_HEADERS_TIMEOUT',
    'CERT_HAS_EXPIRED', 'ERR_TLS_CERT_ALTNAME_INVALID', 'UNABLE_TO_VERIFY_LEAF_SIGNATURE', 'DEPTH_ZERO_SELF_SIGNED_CERT',
    'SELF_SIGNED_CERT_IN_CHAIN'];
  const timeout = 'The site did not answer in time.';
  const notFetched = 'The address could not be fetched.';
  const is = (text) => (output) => output === text;
  return [
    ['a refusal of the checks is shown as it is', { type: 'PublicCheckError', message: 'Choose from 1 to 10 pages.' }, is('Choose from 1 to 10 pages.')],
    ['a limit of the budget is shown as it is', { type: 'AuditLimit', message: 'The HTTP request limit was reached.' }, is('The HTTP request limit was reached.')],
    ['a refusal with a network code still shows its own text', { type: 'PublicCheckError', message: 'Own text.', code: 'ECONNRESET' }, is('Own text.')],
    ['a timeout of the reader', { type: 'DOMException', name: 'TimeoutError', message: 'The operation was aborted due to timeout' }, is(timeout)],
    ['an abort of the reader', { type: 'DOMException', name: 'AbortError', message: 'This operation was aborted' }, is(timeout)],
    ['an error named AbortError', { type: 'Error', name: 'AbortError', message: 'stopped' }, is(timeout)],
    ['a timeout wins over a network code', { type: 'DOMException', name: 'TimeoutError', message: 'x', code: 'ECONNRESET' }, is(timeout)],
    ...networkCodes.map((code) => ['the code ' + code + ' on the error', { type: 'Error', message: 'raw ' + code, code }, (output) => output !== 'raw ' + code]),
    ...networkCodes.map((code) => ['the code ' + code + ' on the cause', { type: 'TypeError', message: 'fetch failed', causeCode: code },
      (output) => output !== notFetched]),
    ['the code on the error wins over the code on its cause', { type: 'TypeError', message: 'fetch failed', code: 'ECONNRESET', causeCode: 'ECONNREFUSED' },
      is('The site closed the connection.')],
    ['an unknown code on the error hides a known code on its cause', { type: 'Error', message: 'raw words', code: 'EPROTO', causeCode: 'ECONNRESET' },
      is('raw words')],
    ['a code that is no text is passed over for the cause', { type: 'Error', message: 'raw words', code: 5, causeCode: 'ECONNRESET' },
      is('The site closed the connection.')],
    ['a plain error with an unknown code shows its raw text', { type: 'Error', message: 'getaddrinfo EAI_FAIL salon.example', code: 'EAI_FAIL' },
      is('getaddrinfo EAI_FAIL salon.example')],
    ['the robots refusal of the crawler is said for a person', { type: 'Error', message: 'Crawl disallowed by robots.txt.' },
      (output) => output.startsWith("This site's robots.txt")],
    ['the scope refusal of the crawler is said for a person', { type: 'Error', message: 'The crawl is limited to public pages on the project domain.' },
      is('Only public web pages on ports 80 and 443 can be checked.')],
    ['a plain error shows its text', { type: 'Error', message: 'Page exceeds redirect limit.' }, is('Page exceeds redirect limit.')],
    ['a plain error without text shows nothing', { type: 'Error', message: '' }, is('')],
    ['a type error is never shown', { type: 'TypeError', message: 'private words' }, is(notFetched)],
    ['a redirect to another site is not a plain error', { type: 'ForeignRedirect', target: 'https://elsewhere.example/' }, is(notFetched)],
    ['a thrown text', { type: 'text', message: 'boom' }, is(notFetched)],
    ['null', { type: 'null' }, is(notFetched)],
    ['nothing', { type: 'undefined' }, is(notFetched)],
    ['an object with a known code', { type: 'object', code: 'ECONNRESET' }, is('The site closed the connection.')],
    ['an object with a message only', { type: 'object', message: 'words' }, is(notFetched)],
  ];
}

function makeError(description, classes) {
  const { type, message, name, code, causeCode, target } = description;
  if (type === 'text') return message;
  if (type === 'null') return null;
  if (type === 'undefined') return undefined;
  if (type === 'object') return { ...description, type: undefined };
  if (type === 'ForeignRedirect') return new classes.ForeignRedirect(new URL(target));
  let error = new Error(message);
  if (type === 'TypeError') error = new TypeError(message);
  if (type === 'PublicCheckError') error = new classes.PublicCheckError(message);
  if (type === 'AuditLimit') error = new classes.AuditLimit(message);
  if (type === 'DOMException') error = new DOMException(message, name);
  if (name && type !== 'DOMException') error.name = name;
  if (code !== undefined) Object.defineProperty(error, 'code', { value: code, enumerable: true });
  if (causeCode !== undefined) error.cause = Object.assign(new Error(causeCode), { code: causeCode });
  return error;
}

function addressCases() {
  const allowed = (output) => output === 'allowed';
  const refused = fails('public internet addresses');
  const literal = (address) => ['typed', address];
  const named = (...addresses) => ['named', addresses];
  return [
    ['a public address', literal('93.184.215.14'), allowed],
    ['loopback', literal('127.0.0.1'), refused],
    ['another loopback', literal('127.8.9.10'), refused],
    ['10/8', literal('10.0.0.8'), refused],
    ['172.16/12', literal('172.16.0.1'), refused],
    ['the last of 172.16/12', literal('172.31.255.255'), refused],
    ['just past 172.16/12', literal('172.32.0.1'), allowed],
    ['192.168/16', literal('192.168.1.4'), refused],
    ['link-local and the cloud metadata address', literal('169.254.169.254'), refused],
    ['shared address space', literal('100.64.0.1'), refused],
    ['0.0.0.0', literal('0.0.0.0'), refused],
    ['broadcast', literal('255.255.255.255'), refused],
    ['multicast', literal('224.0.0.1'), refused],
    ['documentation', literal('192.0.2.1'), refused],
    ['benchmarking', literal('198.18.0.1'), refused],
    ['reserved', literal('240.0.0.1'), refused],
    ['IPv6 loopback', literal('[::1]'), refused],
    ['IPv6 unspecified', literal('[::]'), refused],
    ['IPv6 link-local', literal('[fe80::1]'), refused],
    ['IPv6 unique local', literal('[fd12:3456::1]'), refused],
    ['IPv6 multicast', literal('[ff02::1]'), refused],
    ['IPv6 documentation', literal('[2001:db8::1]'), refused],
    ['IPv6 6to4', literal('[2002:c000:204::1]'), refused],
    ['IPv6 Teredo', literal('[2001::1]'), refused],
    ['IPv6 NAT64 of a private address', literal('[64:ff9b::a00:8]'), refused],
    ['IPv4 inside IPv6, private', literal('[::ffff:10.0.0.8]'), refused],
    ['IPv4 inside IPv6, public', literal('[::ffff:93.184.215.14]'), allowed],
    ['a public IPv6 address', literal('[2606:4700::6810:84e5]'), allowed],
    ['a name with a public address', named('93.184.215.14'), allowed],
    ['a name with a public and a private address', named('93.184.215.14', '10.0.0.8'), refused],
    ['a name with no address', named(), refused],
    ['a name with a public IPv6 address only', named('2606:4700::6810:84e5'), allowed],
    ['a name with IPv4 inside IPv6, loopback', named('::ffff:127.0.0.1'), refused],
    ['an operator who allows private addresses', ['named, private allowed', ['10.0.0.8']], allowed],
  ];
}

function scopeCases() {
  const domain = 'salon.example';
  const inScope = (output) => output === 'in scope';
  const long = (length) => 'https://salon.example/' + 'a'.repeat(length - 'https://salon.example/'.length);
  return [
    ['the site itself', ['https://salon.example/a', domain], inScope],
    ['www', ['https://www.salon.example/', domain], inScope],
    ['a deeper name', ['https://a.b.salon.example/', domain], inScope],
    ['a name that only ends the same', ['https://badsalon.example/', domain], fails('limited to public pages')],
    ['another site', ['https://elsewhere.example/', domain], fails('limited to public pages')],
    ['port 80 named on https', ['https://salon.example:80/', domain], inScope],
    ['port 443 named on http', ['http://salon.example:443/', domain], inScope],
    ['port 8080', ['https://salon.example:8080/', domain], fails('limited to public pages')],
    ['ftp', ['ftp://salon.example/', domain], fails('HTTP and HTTPS')],
    ['a password', ['https://a:b@salon.example/', domain], fails('without credentials')],
    ['2048 signs', [long(2048), domain], inScope],
    ['2049 signs', [long(2049), domain], fails('2048-character')],
    ['too long and on another site: the length is said first', [long(2049).replace('salon.example', 'other.example'), domain], fails('2048-character')],
  ];
}

export default async function pageFunctions(tools, answers) {
  const checks = await tools.old(built(checksFile));
  const crawler = await tools.old(built(readerFiles[0]));
  const { pinnedAgent } = await tools.old(built(readerFiles[1]));
  const { AuditLimit } = await tools.old(built(readerFiles[4]));
  const classes = { PublicCheckError: checks.PublicCheckError, AuditLimit, ForeignRedirect: crawler.ForeignRedirect };
  const counts = {};
  counts.targets = await namedCases(tools, 'pages-targets', [checksFile], (typed) => checks.publicTarget(typed).href,
    targetCases().map(([name, typed, shows]) => [name, [typed], shows]), answers);
  counts.failures = await namedCases(tools, 'pages-failures', [checksFile], (description) => checks.describeFailure(makeError(description, classes)),
    failureCases().map(([name, description, shows]) => [name, [description], shows]), answers);
  const agentFor = async (form, addresses) => {
    const host = form === 'typed' ? addresses : 'named.example';
    const records = [addresses].flat().map((address) => ({ address, family: address.includes(':') ? 6 : 4 }));
    const options = { lookup: async () => records, allowPrivate: form === 'named, private allowed' };
    const agent = await pinnedAgent(new URL('https://' + host + '/'), options);
    await agent.close();
    return 'allowed';
  };
  counts.addresses = await namedCases(tools, 'pages-addresses', [readerFiles[1]], agentFor, addressCases(), answers);
  const scope = (address, domain) => {
    crawler.checkScope(new URL(address), domain);
    return 'in scope';
  };
  counts.scope = await namedCases(tools, 'pages-scope', [readerFiles[0], readerFiles[5]], scope, scopeCases(), answers);
  return counts;
}
