// SPDX-License-Identifier: Apache-2.0
// Servers one test starts for itself, because it needs other settings than the shared one: with sign-in for people, or as
// the demo.
import { randomBytes } from 'node:crypto';
import { ownPlace } from './addresses.ts';
import { type Pinler, type Settings, type StandIn, startPinler } from './pinler.ts';

export type SocialProvider = 'google' | 'github' | 'facebook' | 'linkedin';

export interface SignInMethods {
  everId: boolean;
  emailPassword: boolean;
  magicLink: boolean;
  social: SocialProvider[];
}

const everIdClient = { clientId: 'pinler', clientSecret: 'made-up-client-secret' };
const socialClient = (name: SocialProvider) => ({ clientId: `made-up-${name}`, clientSecret: 'made-up-secret' });

/** The settings for these ways to sign in. The ones that are off are set to nothing, so a restart can take them away. */
export function signInSettings({ everId, emailPassword, magicLink, social }: SignInMethods, standIn: StandIn): Settings {
  const all: SocialProvider[] = ['google', 'github', 'facebook', 'linkedin'];
  const ofSocial = all.flatMap((name) => {
    const { clientId, clientSecret } = socialClient(name);
    const isOn = social.includes(name);
    const prefix = `PINLER_AUTH_${name.toUpperCase()}_CLIENT`;
    return [
      [`${prefix}_ID`, isOn ? clientId : ''],
      [`${prefix}_SECRET`, isOn ? clientSecret : ''],
    ];
  });
  return {
    ...Object.fromEntries(ofSocial),
    PINLER_AUTH_MAGIC_LINK: String(magicLink),
    PINLER_AUTH_EMAIL_PASSWORD: String(emailPassword),
    PINLER_EVER_ID_ISSUER: everId ? standIn.origin : '',
    PINLER_EVER_ID_CLIENT_ID: everId ? everIdClient.clientId : '',
    PINLER_EVER_ID_CLIENT_SECRET: everId ? everIdClient.clientSecret : '',
  };
}

/**
 * The issuer behind "Sign in with Ever ID". A test answers the page of the issuer with `authorize`. It stands at the
 * origin of the stand-in, because the server refuses an issuer with a path.
 */
function issuerOf(standIn: StandIn) {
  const { origin } = standIn;
  const { identity } = standIn.book;
  return {
    origin,
    /** The path of Pinler the issuer sends this person back to. */
    authorize(url: string, app: string, id: string, email: string, claims: Record<string, unknown> = {}): string {
      identity.change('ever-id', { person: { id, email, name: 'Researcher', claims } });
      const answer = identity.take({ method: 'GET', url, headers: {}, body: '', own: origin });
      const back = new URL(answer?.headers.location ?? 'about:blank');
      if (back.origin !== app) throw new Error(`The issuer refused ${url}: ${JSON.stringify(answer)}`);
      return back.pathname + back.search;
    },
    /** Every attempt to sign out at the issuer. */
    get logouts() {
      const asked = standIn.received.filter(({ url }) => url.startsWith(`${origin}/logout`));
      return asked.map(({ url, status }) => ({ url, accepted: status === 302 }));
    },
  };
}

function mailboxOf(standIn: StandIn) {
  return {
    messages: standIn.messages,
    /** The path and the parameters of the link in the last mail that holds `part`. */
    latestPath(part: string): string {
      const links: string[] = standIn.messages.at(-1)?.text.match(/https?:\/\/[^\s<>]+/g) ?? [];
      const link = new URL(links.find((found) => found.includes(part)) ?? 'about:blank');
      return link.pathname + link.search;
    },
  };
}

/** A server where people have accounts. */
export async function startAccountHost(wanted: Partial<SignInMethods> = {}) {
  const methods = { everId: true, emailPassword: true, magicLink: true, social: [], ...wanted };
  const operator = randomBytes(36).toString('base64url');
  const pinler = await startPinler(
    (standIn) => ({
      ...signInSettings(methods, standIn),
      PINLER_API_KEYS: JSON.stringify({ operator }),
      PINLER_METERED_RUN_LIMITS: JSON.stringify({ operator: 0 }),
      PINLER_AUTH_URL: ownPlace.web,
      PINLER_AUTH_SECRET: randomBytes(40).toString('base64url'),
      PINLER_AUTH_SMTP_URL: standIn.mailUrl,
      PINLER_AUTH_EMAIL_FROM: 'Pinler <research@example.test>',
    }),
    ownPlace,
  );
  const { standIn } = pinler;
  const social = methods.social.map((name) => [name, socialClient(name)]);
  // The server takes an issuer that is an origin and nothing more, so it is the stand-in itself.
  const everId = { issuer: '/', ...everIdClient };
  standIn.book.add({ identity: { 'ever-id': everId, ...Object.fromEntries(social) } }, '.');
  return {
    ...pinler,
    origin: ownPlace.web,
    api: ownPlace.api,
    issuer: issuerOf(standIn),
    mailbox: mailboxOf(standIn),
    operator,
    /** Starts the server again with these ways to sign in and no other. */
    offer: (offered: SignInMethods) => pinler.restart(signInSettings(offered, standIn)),
    /** Starts the server again with a model for each of these workspaces. */
    configureWorkspaceModels: (models: object) =>
      pinler.restart({ PINLER_CHAT_WORKSPACES: JSON.stringify(models) }),
  };
}

/** The demo, with its role logins. */
export async function startDemoHost(): Promise<Pinler & { origin: string; api: string }> {
  const demo = { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: randomBytes(32).toString('base64url'), PINLER_API_KEYS: '' };
  const pinler = await startPinler(() => demo, ownPlace);
  return { ...pinler, origin: ownPlace.web, api: ownPlace.api };
}
