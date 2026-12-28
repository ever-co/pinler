// SPDX-License-Identifier: Apache-2.0
// The people of the example: an owner with a team, an editor, a viewer, a visitor without an account, and open, used and
// revoked invitations and keys. Everyone signs in with the link of a mail, so no password exists anywhere.
import { createHash, randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { addresses } from './settings.mjs';

const people = {
  owner: { name: 'Marie Laurent', email: 'marie.laurent@slotwise.example.com' },
  editor: { name: 'Dana Reyes', email: 'dana.reyes@slotwise.example.com' },
  viewer: { name: 'Noor Haddad', email: 'noor.haddad@slotwise.example.com' },
};
export const visitorSite = 'visitor.example.com';

const sessionCookie = 'pinler-id.session_token';
const mailLimitMs = 20_000;

async function mailsTo(email) {
  const messages = await (await fetch(addresses.standIn + '/_standin/mail')).json();
  return messages.filter(({ to }) => to.includes(email));
}

async function nextMail(email, known) {
  const limit = Date.now() + mailLimitMs;
  while (Date.now() < limit) {
    const mails = await mailsTo(email);
    if (mails.length > known) return mails.at(-1);
    await wait(100);
  }
  throw new Error('No mail arrived for ' + email + '.');
}

function cookieOf(response) {
  const found = response.headers.getSetCookie().find((cookie) => cookie.startsWith(sessionCookie + '='));
  if (!found) throw new Error('Nobody was signed in: ' + response.status + '.');
  return found.slice(sessionCookie.length + 1).split(';')[0];
}

const jsonCall = (body, headers = {}) => ({ method: 'POST', body: JSON.stringify(body),
  headers: { 'content-type': 'application/json', origin: addresses.web, ...headers } });

async function answerOf(response, what) {
  const text = await response.text();
  if (!response.ok) throw new Error(what + ' answered ' + response.status + ': ' + text);
  return text ? JSON.parse(text) : null;
}

// Signs a person in through the web app and gives back the session cookie, as the browser keeps it.
async function signInByMail(email) {
  const known = (await mailsTo(email)).length;
  const asked = await fetch(addresses.web + '/api/auth/sign-in/magic-link', jsonCall({ email, callbackURL: '/' }));
  await answerOf(asked, 'The request for a mail link');
  const { text } = await nextMail(email, known);
  const link = /https?:\/\/\S+/.exec(text)?.[0];
  if (!link) throw new Error('The mail for ' + email + ' holds no link.');
  return cookieOf(await fetch(link, { redirect: 'manual' }));
}

// Asks the app for the address of a provider, lets the stand-in sign the person in there, and returns to the app with the
// code. `cookies` are those of a browser that is signed in already and adds a way to sign in.
async function throughProvider(provider, call, cookies = '') {
  const asked = await fetch(addresses.web + '/api/auth/' + call, jsonCall({ provider, callbackURL: '/', disableRedirect: true }, { cookie: cookies }));
  const state = asked.headers.getSetCookie().map((cookie) => cookie.split(';')[0]);
  const { url } = await answerOf(asked, 'The sign-in with ' + provider);
  const signedIn = await fetch(addresses.standIn + '/outside', { redirect: 'manual', headers: { 'x-standin-url': url } });
  const returnTo = signedIn.headers.get('location');
  if (!returnTo) throw new Error('The stand-in refused the sign-in with ' + provider + ': ' + (await signedIn.text()));
  const returned = await fetch(returnTo, { redirect: 'manual', headers: { cookie: [cookies, ...state].filter(Boolean).join('; ') } });
  const target = returned.headers.get('location') ?? '';
  if (returned.status !== 302 || target.includes('error')) throw new Error(provider + ' ended with ' + returned.status + ' ' + target);
  return returned;
}

const leadingZeroBits = (digest) => digest.reduce(({ bits, done }, byte) => {
  if (done) return { bits, done };
  return { bits: bits + Math.clz32(byte) - 24, done: byte !== 0 };
}, { bits: 0, done: false }).bits;

// A visitor gets a workspace without an account after a small piece of work, as the start page does it.
async function startVisitor() {
  const address = addresses.web + '/api/auth/anonymous';
  const { challenge, bits } = await answerOf(await fetch(address), 'The start of a visitor');
  let proof = 0;
  const isEnough = () => leadingZeroBits(createHash('sha256').update(challenge + ':' + proof.toString(36)).digest()) >= bits;
  while (!isEnough()) proof += 1;
  const started = await fetch(address, jsonCall({ challenge, proof: proof.toString(36) }));
  if (!started.ok) await answerOf(started, 'The start of a visitor');
  return cookieOf(started);
}

async function isSignedIn(session) {
  const response = await fetch(addresses.api + '/v1/auth/session', { headers: { authorization: 'PinlerSession ' + session } });
  return response.ok;
}

// The app sends a person only a few mails an hour and starts few visitors, so a session is kept until it has ended.
const sessionFile = (folder) => join(folder, 'sessions.json');
const keptSessions = async (folder) => (existsSync(sessionFile(folder)) ? JSON.parse(await readFile(sessionFile(folder), 'utf8')) : {});

async function newSession(who) {
  if (who === 'visitor') return startVisitor();
  if (who === 'linked') return cookieOf(await throughProvider('ever-id', 'sign-in/social'));
  return signInByMail(people[who].email);
}

// `who` is owner, editor, viewer, visitor, or linked for the person who came with Ever ID. The answer is the cookie of a
// signed-in browser.
export async function sessionCookieOf(folder, who) {
  const sessions = await keptSessions(folder);
  const kept = sessions[who];
  const value = kept && (await isSignedIn(kept)) ? kept : await newSession(who);
  await writeFile(sessionFile(folder), JSON.stringify({ ...sessions, [who]: value }));
  return { name: sessionCookie, value, url: addresses.web };
}

function personClient(session) {
  const headers = { authorization: 'PinlerSession ' + session, 'content-type': 'application/json' };
  return async (method, path, body) => {
    const response = await fetch(addresses.api + '/v1/' + path, { method, headers, body: body && JSON.stringify(body) });
    return answerOf(response, method + ' ' + path);
  };
}

// An account by password carries a name, which one by mail link does not. The password is thrown away at once.
async function createAccount(name, email) {
  const body = { name, email, password: randomUUID(), callbackURL: '/' };
  await answerOf(await fetch(addresses.web + '/api/auth/sign-up/email', jsonCall(body)), 'The new account');
  const { text } = await nextMail(email, 0);
  const link = /https?:\/\/\S+/.exec(text)?.[0];
  await fetch(link, { redirect: 'manual' });
  return signInByMail(email);
}

async function createKeys(session) {
  const headers = { cookie: sessionCookie + '=' + session };
  const create = async (name, scope) => {
    const response = await fetch(addresses.web + '/api/auth/create-integration-key', jsonCall({ name, scope }, headers));
    return (await answerOf(response, 'The integration key')).record;
  };
  await create('Monthly report', 'read');
  await create('Writing agent', 'research');
  const { id } = await create('Old laptop', 'research');
  const revoked = await fetch(addresses.web + '/api/auth/revoke-integration-key', jsonCall({ id }, headers));
  await answerOf(revoked, 'Revoking the integration key');
}

export async function fillPeople(folder) {
  const sessions = {};
  for (const [who, { name, email }] of Object.entries(people)) sessions[who] = await createAccount(name, email);
  sessions.visitor = await startVisitor();
  sessions.linked = await newSession('linked');
  for (const provider of ['google', 'github']) await throughProvider(provider, 'link-social', sessionCookie + '=' + sessions.linked);
  await writeFile(sessionFile(folder), JSON.stringify(sessions));
  const owner = personClient(sessions.owner);
  await owner('POST', 'projects', { name: 'Slotwise', domain: 'slotwise.example.com' });
  await personClient(sessions.visitor)('POST', 'projects', { name: visitorSite, domain: visitorSite });
  let sharedWorkspace = null;
  for (const role of ['editor', 'viewer']) {
    const { token } = await owner('POST', 'workspace/invitations', { role });
    const accepted = await personClient(sessions[role])('POST', 'invitations/accept', { token });
    sharedWorkspace = accepted.tenant;
  }
  const revoked = await owner('POST', 'workspace/invitations', { role: 'viewer' });
  await owner('DELETE', 'workspace/invitations/' + revoked.invitation.id);
  const open = await owner('POST', 'workspace/invitations', { role: 'viewer' });
  await createKeys(sessions.owner);
  return { invitation: open.token, sharedWorkspace };
}
