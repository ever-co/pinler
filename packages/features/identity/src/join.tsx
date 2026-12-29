// SPDX-License-Identifier: Apache-2.0
// The page an invitation link opens. Only an account joins a workspace: whoever has none signs in or signs up here, and
// the invitation waits in this browser meanwhile.
import { ErrorMessage, ProductLogo } from '@ever-pinler/kit-ui';
import '@ever-pinler/kit-ui/entry.css';
import { ApiError, openInWorkspace } from '@ever-pinler/runtime-api-client';
import { acceptWorkspaceInvitation, previewWorkspaceInvitation } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import {
  type Boot,
  chooseWorkspace,
  endSession,
  forgetInvitation,
  keepInvitation,
  readBoot,
} from '@ever-pinler/runtime-web-client';
import type { JSX } from '@solidjs/web';
import { createEffect, createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import styles from './identity.module.css';
import { takeInvitation } from './invitation.ts';
import { personName, roleInSentence, roleSummary, workspaceName } from './people.ts';
import SignInCard from './sign-in.tsx';
import { text } from './texts/texts.ts';

type Offer = Awaited<ReturnType<typeof previewWorkspaceInvitation>>;

/** A link opened on this page, and which one: the same page may be given another. */
interface OpenedLink {
  place: number;
  token: string;
}

const bootKey = ['identity', 'join', 'session'];
const page = '/join';
const signUp = `${page}?mode=signup`;
const signIn = `${page}?provider=ever-id`;
/** What the server says of the link itself: it is spent, or the person is in the workspace already. */
const aboutTheLink = [404, 409];

/** Another tab chose another workspace or signed somebody else in, so this page may name the wrong account. */
const isElsewhere = (error: unknown) => error instanceof ApiError && error.code === 'workspace_changed';
const isAboutTheLink = (error: unknown) =>
  error instanceof ApiError && aboutTheLink.includes(error.status) && !isElsewhere(error);
const hasNoSession = (error: unknown) => error instanceof ApiError && error.status === 401;

/** An account, and not a visitor: they work without one until they sign up. */
const hasAccount = (boot: Boot) => boot.session === 'account' && boot.visitor === undefined;

/** The visitor chose to sign up or to sign in, or came back from a provider that refused. */
const choseSignIn = () => ['mode', 'provider', 'error'].some((mark) => new URLSearchParams(window.location.search).has(mark));

const inviterOf = ({ invitedBy }: Offer) => (invitedBy ? personName(invitedBy) : text('someone'));

function Shell(props: { title: string; children: JSX.Element }) {
  return (
    <main id="content" class="login-shell">
      <div class="login-brand">
        <ProductLogo />
      </div>
      <div class="login-grid">
        <div class="login-intro">
          <span class="rule" />
          <p>{text('sharedWorkspace')}</p>
          <h1>{text('joinTitle')}</h1>
          <p>{text('joinText')}</p>
        </div>
        <section class={`panel login-form ${styles.card}`} aria-labelledby="join-heading">
          <h2 id="join-heading">{props.title}</h2>
          {props.children}
        </section>
      </div>
    </main>
  );
}

function OpenWorkspace() {
  return (
    <div class={styles.links}>
      <a class="text-link" href="/">
        {text('openWorkspace')}
      </a>
    </div>
  );
}

function Reading() {
  return (
    <Shell title={text('invitation')}>
      <p role="status">{text('readingInvitation')}</p>
    </Shell>
  );
}

function Refused(props: { error: unknown; onAgain: () => void }) {
  const reason = () => (isAboutTheLink(props.error) ? (props.error as ApiError).message : text('invitationUnreadable'));
  return (
    <Shell title={text('invitationRefused')}>
      <p role="alert">{reason()}</p>
      <Show when={!isAboutTheLink(props.error)}>
        <div>
          <button type="button" onClick={() => props.onAgain()}>
            {text('tryAgain')}
          </button>
        </div>
      </Show>
      <OpenWorkspace />
    </Shell>
  );
}

/** Nobody knows whether they joined. The server answers the person who used a link the same again. */
function Unanswered(props: { error: unknown; onAgain: () => void }) {
  const said = () => (props.error instanceof ApiError && props.error.status < 500 ? props.error.message : undefined);
  return (
    <Shell title={text('invitation')}>
      <p role="alert">{said() ?? text('joiningUnanswered')}</p>
      <div>
        <button type="button" onClick={() => props.onAgain()}>
          {text('tryAgain')}
        </button>
      </div>
      <OpenWorkspace />
    </Shell>
  );
}

/** The offer was read for another account or workspace. It is read again before anybody joins. */
function Elsewhere(props: { error: unknown; token: string }) {
  function loadAgain() {
    keepInvitation(props.token);
    window.location.reload();
  }
  return (
    <Shell title={text('invitation')}>
      <ErrorMessage error={props.error} />
      <div>
        <button type="button" class="primary" onClick={loadAgain}>
          {text('loadAgain')}
        </button>
      </div>
    </Shell>
  );
}

/** A person by name and address. Anybody chooses their own name, so the address always stands beside it. */
function Who(props: { label: string; name: string; email: string; children?: JSX.Element }) {
  const name = () => personName(props);
  return (
    <div>
      <dt>{props.label}</dt>
      <dd>
        {name()}
        <Show when={name() !== props.email}>
          {' '}
          <span class="muted">{props.email}</span>
        </Show>
        {props.children}
      </dd>
    </div>
  );
}

/** Who invites, whose workspace it is when that is somebody else, and which account would join. */
function People(props: { offer: Offer; isBusy: boolean; onOther: () => void }) {
  const owner = () => {
    const { ownerName, ownerEmail, invitedBy } = props.offer;
    if (!ownerEmail || ownerEmail === invitedBy?.email) return undefined;
    return { name: ownerName ?? '', email: ownerEmail };
  };
  return (
    <dl class={`metadata ${styles.people}`}>
      <Show when={props.offer.invitedBy}>
        {(inviter) => <Who label={text('invitedBy')} name={inviter().name} email={inviter().email} />}
      </Show>
      <Show when={owner()}>
        {(found) => <Who label={text('workspaceOf')} name={found().name} email={found().email} />}
      </Show>
      <Show when={props.offer.joiningAs}>
        {(guest) => (
          <Who label={text('youJoinAs')} name="" email={guest().email}>
            {' '}
            <button type="button" class="text-button" disabled={props.isBusy} onClick={() => props.onOther()}>
              {text('useAnotherAccount')}
            </button>
          </Who>
        )}
      </Show>
    </dl>
  );
}

function Invitation(props: { link: OpenedLink }) {
  const cache = useCache();
  const preview = query(() => ({
    key: ['identity', 'invitation', props.link.place],
    read: (signal) => previewWorkspaceInvitation({ body: { token: props.link.token }, signal }),
    freshFor: Number.POSITIVE_INFINITY,
  }));
  const accept = mutation({
    run: async () => {
      const joined = await acceptWorkspaceInvitation({ body: { token: props.link.token } });
      forgetInvitation();
      // They are in it now. If it cannot be chosen, it stands in the list of the workspace that opens.
      await chooseWorkspace(joined.tenant).catch(() => undefined);
      window.location.assign('/');
    },
  });
  const changeAccount = mutation({
    run: async () => {
      const next = await endSession();
      // Signing out forgot the invitation, and this person goes on with it in another account.
      keepInvitation(props.link.token);
      window.location.assign(next === '/' ? page : next);
    },
  });
  const refusal = () => accept.error() ?? preview.error();
  createEffect(refusal, (error) => {
    if (isAboutTheLink(error)) forgetInvitation();
    // The session ended on this page: the sign-in card comes back, and the link waits as before.
    if (hasNoSession(error)) void cache.invalidate(bootKey);
  });
  // It stays so until the workspace opens: a second click would find the link spent.
  const isJoining = () => accept.working() || accept.succeeded();
  const isLeaving = () => changeAccount.working() || changeAccount.succeeded();
  const unanswered = () => (isAboutTheLink(accept.error()) ? undefined : accept.error());
  return (
    <Switch fallback={<Reading />}>
      <Match when={isElsewhere(refusal())}>
        <Elsewhere error={refusal()} token={props.link.token} />
      </Match>
      <Match when={unanswered()}>{(error) => <Unanswered error={error()} onAgain={() => accept.start()} />}</Match>
      <Match when={refusal()}>{(error) => <Refused error={error()} onAgain={() => preview.readAgain()} />}</Match>
      <Match when={preview.data()}>
        {(offer) => (
          <Shell title={text('invitedYou', { name: inviterOf(offer()) })}>
            <div class="join-offer">
              <p>
                {text('joinBefore')}
                <strong>{workspaceName(offer())}</strong>
                {text('joinAfter', { role: roleInSentence(offer().role), summary: roleSummary(offer().role) })}
              </p>
              <People offer={offer()} isBusy={isJoining() || isLeaving()} onOther={() => changeAccount.start()} />
              <p class="muted">{text('keepYourOwn')}</p>
              <ErrorMessage error={changeAccount.error()} />
              <div class="actions">
                <button
                  type="button"
                  class="primary"
                  disabled={isJoining() || isLeaving()}
                  onClick={() => accept.start()}
                >
                  {isJoining() ? text('joining') : text('joinWorkspace')}
                </button>
                <a class="text-link" href="/" onClick={forgetInvitation}>
                  {text('notNow')}
                </a>
              </div>
            </div>
          </Shell>
        )}
      </Match>
    </Switch>
  );
}

/** A person who works without an account. The offer is for accounts, so they are told before it fails. */
function VisitorDoor() {
  return (
    <Shell title={text('invitation')}>
      <p>{text('signUpToJoin')}</p>
      <div class="join-offer">
        <div class="actions">
          <a class="button-link primary" href={signUp}>
            {text('signUp')}
          </a>
          <a class="text-link" href={signIn}>
            {text('submitSignIn')}
          </a>
        </div>
      </div>
    </Shell>
  );
}

function NoInvitation() {
  return (
    <Shell title={text('noInvitation')}>
      <p>{text('noInvitationText')}</p>
      <OpenWorkspace />
    </Shell>
  );
}

/** Join a workspace. */
export default function Join() {
  let links = 0;
  function openLink(): OpenedLink | undefined {
    links += 1;
    const token = takeInvitation();
    return token === undefined ? undefined : { place: links, token };
  }
  const [link, setLink] = createSignal(openLink());
  const cache = useCache();
  // Whoever signs in on this page works in another workspace from then on, and the calls of the page name that one.
  async function readSession() {
    const boot = await readBoot();
    openInWorkspace(boot.workspace);
    return boot;
  }
  const session = query(() => ({ key: bootKey, read: readSession }));
  // Another link pasted into the address of this page changes only its last part, so the page is not read again.
  const takeAgain = () => {
    if (window.location.hash) setLink(openLink());
  };
  window.addEventListener('hashchange', takeAgain);
  onCleanup(() => window.removeEventListener('hashchange', takeAgain));

  const known = () => session.data();
  /** One person owns an installation on their own computer, and nobody can be invited to it. */
  const isLocal = () => known()?.session === 'local' || known()?.signIn.launchAddress === true;
  const isAccount = () => {
    const boot = known();
    return boot !== undefined && hasAccount(boot);
  };
  // The sign-in leaves this page and comes back without the token. Whoever has an account needs nothing kept.
  const waiting = () => {
    const needsSignIn = known() ? !isAccount() && !isLocal() : session.failed();
    return needsSignIn ? link()?.token : undefined;
  };
  createEffect(waiting, (token) => {
    if (token) keepInvitation(token);
  });
  const mustChoose = () => known()?.visitor !== undefined && !choseSignIn();
  return (
    <Switch fallback={<Reading />}>
      <Match when={!known() && session.failed()}>
        <Refused error={undefined} onAgain={() => session.readAgain()} />
      </Match>
      <Match when={known() && (isLocal() || (isAccount() && !link()))}>
        <NoInvitation />
      </Match>
      <Match when={isAccount() && link()} keyed>
        {(opened) => <Invitation link={opened} />}
      </Match>
      <Match when={known() && mustChoose()}>
        <VisitorDoor />
      </Match>
      <Match when={known()}>
        {(boot) => (
          <SignInCard
            signIn={boot().signIn}
            sourceOffer={boot().sourceOffer}
            onSignedIn={() => cache.invalidate(bootKey)}
          />
        )}
      </Match>
    </Switch>
  );
}
