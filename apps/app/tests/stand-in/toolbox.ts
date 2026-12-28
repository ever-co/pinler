// SPDX-License-Identifier: Apache-2.0
// The toolbox of the stand-in: three made-up services, three jobs, a recipe, runs that found, found nothing and failed,
// connections, a budget and the switch of people search. Runs end at once, with the same answers every time.
import type {
  ToolboxBudget,
  ToolboxConnection,
  ToolboxJob,
  ToolboxPeopleSearch,
  ToolboxRecipe,
  ToolboxRecipeRun,
  ToolboxRun,
  ToolboxTool,
  ToolboxToolDetails,
} from '@ever-pinler/runtime-api-client/api';

type Answer = { status: number; value: unknown };
type Body = Record<string, unknown>;

/** What a test changed: the runs it made, the connections it saved, the budget and the switch of people search. */
export interface ToolboxState {
  runs: ToolboxRun[];
  recipeRuns: ToolboxRecipeRun[];
  connections: ToolboxConnection[];
  /** The keys kept, by service and field, which no answer ever carries. */
  keys: Record<string, Record<string, string>>;
  budget: ToolboxBudget;
  people: ToolboxPeopleSearch;
}

const now = '2026-12-20T09:30:00Z';
const pages = { id: 'pages', title: 'Page Reader', home: 'https://pages.example.com' };
const contacts = { id: 'contacts', title: 'Contact Lookup', home: 'https://contacts.example.com' };
const crm = { id: 'crm', title: 'Own CRM', home: 'https://crm.example.com' };
const terms = (home: string) => ({ checked: '2026-11-30', source: `${home}/terms`, keepDays: 30, note: null });

const linksInput = {
  type: 'object',
  properties: {
    url: { type: 'string', format: 'uri', title: 'Page address', description: 'The page whose links to list.', examples: ['https://harbor-cafe.example.com/'] },
    limit: { type: 'integer', minimum: 1, maximum: 100, default: 20, description: 'How many links at most.' },
    sameSite: { type: 'boolean', title: 'Only links to the same site' },
  },
  required: ['url'],
};
const emailInput = {
  type: 'object',
  properties: {
    fullName: { type: 'string', examples: ['Ada Lane'] },
    firstName: { type: 'string' },
    lastName: { type: 'string' },
    domain: { type: 'string', format: 'hostname', title: 'Domain of the company', examples: ['harbor-cafe.example.com'] },
  },
  required: ['domain'],
  anyOf: [{ required: ['fullName'] }, { required: ['firstName', 'lastName'] }],
};
const companyInput = {
  type: 'object',
  properties: {
    domain: { type: 'string', format: 'hostname', title: 'Domain of the company', examples: ['harbor-cafe.example.com'] },
    country: { type: 'string', enum: ['US', 'GB', 'DE'], description: 'Where to look first.' },
  },
  required: ['domain'],
};

const tools: ToolboxToolDetails[] = [
  {
    id: 'pages.links',
    title: 'Links of a page',
    about: 'Lists the links of one web page with their text.',
    areas: ['search'],
    checked: '2026-11-30',
    costFromUsd: 0,
    effect: 'read',
    job: 'page.links.list',
    needsKey: false,
    personal: false,
    prices: [{ per: 'free' }],
    service: pages,
    gives: 'list',
    input: linksInput as never,
    output: {} as never,
    terms: terms(pages.home),
    example: {
      input: { url: 'https://harbor-cafe.example.com/' } as never,
      answer: [{ url: 'https://harbor-cafe.example.com/menu', text: 'Menu' }] as never,
    },
  },
  {
    id: 'contacts.email',
    title: 'Email of a person',
    about: 'Finds the work email of a person from the name and the domain of the company.',
    areas: ['people', 'sales'],
    checked: '2026-12-01',
    costFromUsd: 0.01,
    effect: 'read',
    job: 'person.email.find',
    needsKey: true,
    personal: true,
    prices: [{ per: 'call', usd: 0.01 }],
    service: contacts,
    gives: 'one',
    input: emailInput as never,
    output: {} as never,
    terms: terms(contacts.home),
    warning: null,
  },
  {
    id: 'contacts.company',
    title: 'Profile of a company',
    about: 'Reads the name, size and country of a company from its domain.',
    areas: ['sales'],
    checked: '2026-12-01',
    costFromUsd: 0.02,
    effect: 'read',
    job: 'company.profile.find',
    needsKey: true,
    personal: false,
    prices: [{ per: 'call', usd: 0.02 }],
    service: contacts,
    gives: 'one',
    input: companyInput as never,
    output: {} as never,
    terms: terms(contacts.home),
  },
];

const jobs: (ToolboxJob & { asks: string[]; input: unknown })[] = [
  {
    id: 'page.links.list',
    title: 'List the links of a page',
    about: 'Every link of one page, with its text.',
    area: 'search',
    gives: 'list',
    keylessTools: 1,
    personal: false,
    tools: 1,
    asks: ['Which pages does this page link to?'],
    input: linksInput,
  },
  {
    id: 'person.email.find',
    title: 'Find the email of a person',
    about: 'The work email of a person, from the name and the domain of the company.',
    area: 'people',
    gives: 'one',
    keylessTools: 0,
    personal: true,
    tools: 1,
    asks: ['What is the email of Ada Lane at Harbor Cafe?'],
    input: emailInput,
  },
  {
    id: 'company.profile.find',
    title: 'Find the profile of a company',
    about: 'Name, size and country of a company, from its domain.',
    area: 'sales',
    gives: 'one',
    keylessTools: 0,
    personal: false,
    tools: 1,
    asks: ['How big is the company behind this domain?'],
    input: companyInput,
  },
];

const recipes: ToolboxRecipe[] = [
  {
    id: 'lead-list',
    title: 'Lead list',
    about: 'The profile of each company, then the email of a person at each.',
    input: { type: 'object', properties: { domains: { type: 'array', items: { type: 'string' }, title: 'Domains' } }, required: ['domains'] },
    result: {},
    steps: [
      { id: 'companies', title: 'Read each company', job: 'company.profile.find', each: 'domains' },
      { id: 'emails', title: 'Find an email at each', job: 'person.email.find', each: 'companies', optional: true },
    ],
  },
];

function runOf(id: string, tool: ToolboxToolDetails, input: Body, fields: Partial<ToolboxRun>): ToolboxRun {
  return {
    id,
    tool: tool.id,
    service: tool.service.id,
    job: tool.job ?? null,
    input: input as never,
    key: tool.needsKey ? 'own' : 'none',
    calls: 1,
    cost: [],
    costUsd: tool.prices[0]?.usd ?? 0,
    keepUntil: '2027-01-19T09:30:00Z',
    leftOut: [],
    nextTools: [],
    personal: tool.personal,
    raw: null as never,
    result: null as never,
    next: null as never,
    total: null as never,
    startedAt: now,
    finishedAt: now,
    state: 'found',
    tried: [],
    ...fields,
  };
}

function linksOf(url: string) {
  return ['menu', 'opening-hours', 'contact'].map((path) => ({ url: new URL(`/${path}`, url).toString(), text: path.replace('-', ' ') }));
}

const firstRuns = (): ToolboxRun[] => {
  const [links, email] = tools as [ToolboxToolDetails, ToolboxToolDetails];
  const home = 'https://harbor-cafe.example.com/';
  return [
    runOf('run-links', links, { url: home }, { result: linksOf(home) as never, startedAt: '2026-12-19T15:02:00Z', finishedAt: '2026-12-19T15:02:01Z' }),
    runOf('run-nothing', email, { fullName: 'Noah Field', domain: 'green-bikes.example.com' }, { state: 'nothing', startedAt: '2026-12-18T11:40:00Z' }),
    runOf('run-refused', email, { fullName: 'Ada Lane', domain: 'harbor-cafe.example.com' }, {
      state: 'failed',
      costUsd: 0,
      error: { code: 'key_refused', message: 'The service refused the key.' },
      startedAt: '2026-12-17T08:15:00Z',
    }),
  ];
};

const field = (id: string, label: string, more: Partial<ToolboxConnection['fields'][number]> = {}) => ({
  id,
  label,
  help: null,
  format: null,
  optional: false,
  options: [],
  secret: false,
  kept: false,
  value: null,
  ...more,
});

export function createToolbox(): ToolboxState {
  return {
    runs: firstRuns(),
    recipeRuns: [],
    connections: [
      {
        service: contacts.id,
        title: contacts.title,
        connected: false,
        canRun: false,
        fields: [field('apiKey', 'API key', { secret: true, help: 'In the settings of your Contact Lookup account.' })],
      },
      {
        service: crm.id,
        title: crm.title,
        connected: true,
        canRun: true,
        changedAt: '2026-12-02T10:00:00Z',
        changedBy: 'person:ines',
        fields: [
          field('server', 'Server', { format: 'origin', value: 'https://crm.harbor-cafe.test' }),
          field('token', 'Token', { secret: true, kept: true }),
          field('region', 'Region', { optional: true, options: ['eu', 'us'], value: 'eu' }),
        ],
      },
    ],
    keys: { crm: { token: 'kept' } },
    budget: { limits: [{ holder: 'workspace', dayUsd: 5, monthUsd: 50, changedAt: '2026-12-01T09:00:00Z' }], spentTodayUsd: 0.01, spentThisMonthUsd: 0.37 },
    people: { on: false, purpose: null, changes: [] },
  };
}

const notFound = (message: string): Answer => ({ status: 404, value: { status: 404, message } });
const conflict = (code: string, message: string): Answer => ({ status: 409, value: { status: 409, code, message } });
const invalid = (message: string, errors: { path: string; message: string }[]): Answer => ({ status: 422, value: { status: 422, message, errors } });

const listed = ({ example: _example, gives: _gives, input: _input, output: _output, terms: _terms, ...tool }: ToolboxToolDetails): ToolboxTool => tool;

function fits(url: URL, item: { title: string; about: string; areas?: string[]; area?: string }, needsKey: boolean, usd: number) {
  const words = (url.searchParams.get('q') ?? '').toLowerCase().split(/\s+/).filter(Boolean);
  const text = `${item.title} ${item.about}`.toLowerCase();
  const area = url.searchParams.get('area');
  const most = url.searchParams.get('mostUsd');
  if (!words.every((word) => text.includes(word))) return false;
  if (area && !(item.areas ?? [item.area]).includes(area)) return false;
  if (url.searchParams.get('keyless') === 'true' && needsKey) return false;
  return most === null || usd <= Number(most);
}

const toolsOf = (job: string) => tools.filter((tool) => tool.job === job);
const connectionOf = (state: ToolboxState, service: string) => state.connections.find((connection) => connection.service === service);

function problemsOf(tool: ToolboxToolDetails, input: Body) {
  const schema = tool.input as unknown as { required: string[]; properties: Record<string, { type: string; format?: string }> };
  const problems = schema.required.filter((name) => !input[name]).map((path) => ({ path, message: 'must be filled in' }));
  const url = input.url;
  if (typeof url === 'string' && !URL.canParse(url)) problems.push({ path: 'url', message: 'must be a web address' });
  return problems;
}

function refusal(state: ToolboxState, tool: ToolboxToolDetails): Answer | undefined {
  const connection = connectionOf(state, tool.service.id);
  if (tool.needsKey && !connection?.canRun) return conflict('needs_key', `Connect your own key for ${tool.service.title} first.`);
  if (tool.personal && !state.people.on) {
    return conflict('people_search_off', 'People search is off in this workspace. An owner turns it on once and names its purpose.');
  }
  return undefined;
}

function run(state: ToolboxState, tool: ToolboxToolDetails, input: Body): Answer {
  const problems = problemsOf(tool, input);
  if (problems.length > 0) return invalid('Check the input of the tool.', problems);
  const refused = refusal(state, tool);
  if (refused) return refused;
  const id = `run-${state.runs.length + 1}`;
  const result = tool.id === 'pages.links' ? linksOf(String(input.url)) : { email: 'ada.lane@harbor-cafe.example.com', confidence: 0.92 };
  const made = runOf(id, tool, input, { result: result as never });
  state.runs.unshift(made);
  state.budget.spentTodayUsd += made.costUsd ?? 0;
  return { status: 200, value: made };
}

function check(state: ToolboxState, service: string): Answer {
  const connection = connectionOf(state, service);
  if (!connection) return notFound('Service was not found.');
  if (service === crm.id) {
    const message = `The catalog names no call to check ${connection.title} with, so it was not asked. Run one of its tools to try the connection.`;
    return { status: 200, value: { service, checked: false, ok: false, message, tool: null, run: null } };
  }
  if (!connection.canRun) return conflict('needs_key', `Connect your own key for ${connection.title} first.`);
  const tool = tools[2] as ToolboxToolDetails;
  const refused = state.keys[service]?.apiKey === 'refused';
  const made = runOf(`run-${state.runs.length + 1}`, tool, { domain: 'example.com' }, refused
    ? { state: 'failed', costUsd: 0, error: { code: 'key_refused', message: 'The service refused the key.' } }
    : { result: { name: 'Example', size: '11-50', country: 'US' } as never });
  state.runs.unshift(made);
  const message = refused ? 'The service refused the key.' : `${connection.title} answered with this connection.`;
  return { status: 200, value: { service, checked: true, ok: !refused, message, tool: tool.id, run: made } };
}

function save(state: ToolboxState, service: string, body: Body): Answer {
  const connection = connectionOf(state, service);
  if (!connection) return notFound('Service was not found.');
  const given = (body.fields ?? {}) as Record<string, string | null>;
  const keys = (state.keys[service] ??= {});
  const errors: { path: string; message: string }[] = [];
  for (const one of connection.fields) {
    const value = given[one.id];
    if (one.secret) {
      if (typeof value === 'string') keys[one.id] = value;
      if (value === null) delete keys[one.id];
      if (!one.optional && !keys[one.id]) errors.push({ path: `fields.${one.id}`, message: 'is a key this service needs: fill it in' });
    } else if (!value && !one.optional) errors.push({ path: `fields.${one.id}`, message: 'must be filled in' });
  }
  if (errors.length > 0) return invalid('Check the fields of the connection.', errors);
  for (const one of connection.fields) {
    if (one.secret) one.kept = Boolean(keys[one.id]);
    else one.value = given[one.id] ?? null;
  }
  Object.assign(connection, { connected: true, canRun: true, changedAt: now, changedBy: 'person:ines' });
  return { status: 200, value: connection };
}

function remove(state: ToolboxState, service: string): Answer {
  const connection = connectionOf(state, service);
  if (!connection) return notFound('Service was not found.');
  delete state.keys[service];
  for (const one of connection.fields) Object.assign(one, { kept: false, value: null });
  Object.assign(connection, { connected: false, canRun: false, changedAt: null, changedBy: null });
  return { status: 200, value: connection };
}

function plan(recipe: ToolboxRecipe, body: Body) {
  const sample = body.sample === true;
  const steps = (recipe.steps as { id: string; title: string; job: string; each?: string; optional?: boolean }[]).map((step) => {
    const tool = toolsOf(step.job)[0];
    return {
      id: step.id,
      title: step.title,
      job: step.job,
      tool: tool?.id ?? null,
      needsKey: tool?.needsKey ?? false,
      each: Boolean(step.each),
      optional: Boolean(step.optional),
      calls: sample ? 3 : 25,
      mostUsd: tool ? (sample ? 3 : 25) * (tool.prices[0]?.usd ?? 0) : null,
    };
  });
  const mostUsd = steps.reduce((all, step) => all + (step.mostUsd ?? 0), 0);
  return { recipe: recipe.id, sample, steps, calls: steps.reduce((all, step) => all + step.calls, 0), mostUsd, canRun: false };
}

function answerRecipes(state: ToolboxState, method: string, parts: string[], body: Body): Answer {
  const [id, action] = parts;
  if (!id) return { status: 200, value: recipes };
  const recipe = recipes.find((one) => one.id === id);
  if (!recipe) return notFound('Recipe was not found.');
  if (method === 'POST' && action === 'plan') return { status: 200, value: plan(recipe, body) };
  if (method === 'POST' && action === 'runs') {
    const made: ToolboxRecipeRun = {
      id: `recipe-run-${state.recipeRuns.length + 1}`,
      recipe: recipe.id,
      input: body.input,
      sample: body.sample === true,
      state: 'failed',
      step: 0,
      calls: 0,
      costUsd: 0,
      error: `Connect your own key for ${contacts.title} first.`,
      notes: [],
      runs: [],
      startedAt: now,
      finishedAt: now,
    };
    state.recipeRuns.unshift(made);
    return { status: 202, value: made };
  }
  return { status: 200, value: recipe };
}

function answerTools(state: ToolboxState, method: string, parts: string[], url: URL, body: Body): Answer {
  const [id, action] = parts;
  if (!id) return { status: 200, value: tools.filter((tool) => fits(url, tool, tool.needsKey, tool.costFromUsd ?? 0)).map(listed) };
  const tool = tools.find((one) => one.id === id);
  if (!tool) return notFound('Tool was not found.');
  const input = (body.input ?? {}) as Body;
  if (method === 'POST' && action === 'price') {
    const problems = problemsOf(tool, input);
    if (problems.length > 0) return invalid('Check the input of the tool.', problems);
    return { status: 200, value: { mostUsd: tool.prices[0]?.usd ?? 0, most: [], mostOwn: [], longestSeconds: 30, waits: false } };
  }
  if (method === 'POST' && action === 'runs') return run(state, tool, input);
  return { status: 200, value: tool };
}

function answerJobs(state: ToolboxState, method: string, parts: string[], url: URL, body: Body): Answer {
  const [id, action] = parts;
  if (!id) return { status: 200, value: jobs.filter((job) => fits(url, job, job.keylessTools === 0, 0)).map(({ asks: _asks, input: _input, ...job }) => job) };
  const job = jobs.find((one) => one.id === id);
  if (!job) return notFound('Job was not found.');
  const tool = toolsOf(job.id)[0] as ToolboxToolDetails;
  if (method === 'POST' && action === 'runs') return run(state, tool, (body.input ?? {}) as Body);
  return { status: 200, value: { ...job, output: {}, toolList: toolsOf(job.id).map(listed) } };
}

function answerRuns(state: ToolboxState, parts: string[]): Answer {
  const [id] = parts;
  if (!id) return { status: 200, value: state.runs };
  const found = state.runs.find((one) => one.id === id);
  return found ? { status: 200, value: found } : notFound('Run was not found.');
}

function setPeople(state: ToolboxState, body: Body): Answer {
  const on = body.on === true;
  const purpose = typeof body.purpose === 'string' ? body.purpose.trim() : '';
  if (on && (purpose.length < 10 || purpose.length > 500)) {
    return invalid('Name the purpose of people search.', [{ path: 'purpose', message: 'must say in 10 to 500 characters what people search is for' }]);
  }
  state.people.changes.unshift({ on, purpose: on ? purpose : null, changedBy: 'person:ines', changedAt: now });
  Object.assign(state.people, { on, purpose: on ? purpose : null });
  return { status: 200, value: state.people };
}

function setBudget(state: ToolboxState, body: Body): Answer {
  const limits = { dayUsd: body.dayUsd as number | null, monthUsd: body.monthUsd as number | null };
  const wrong = Object.entries(limits).filter(([, usd]) => typeof usd === 'number' && usd < 0);
  if (wrong.length > 0) return invalid('Check the budget.', wrong.map(([path]) => ({ path, message: 'must be zero or more' })));
  const others = state.budget.limits.filter(({ holder }) => holder !== 'workspace');
  const isSet = limits.dayUsd !== null || limits.monthUsd !== null;
  state.budget.limits = isSet ? [{ holder: 'workspace', ...limits, changedAt: now }, ...others] : others;
  return { status: 200, value: state.budget };
}

const toolboxPath = '/api/v1/toolbox/';

export const isToolboxAddress = (pathname: string) => pathname.startsWith(toolboxPath);

/** The answer of the toolbox at `url`, as the real server gives it. */
export function answerToolbox(state: ToolboxState, method: string, url: URL, body: Body = {}): Answer {
  const [kind = '', ...parts] = url.pathname.slice(toolboxPath.length).split('/').map(decodeURIComponent);
  const [service = '', action] = parts;
  if (kind === 'tools') return answerTools(state, method, parts, url, body);
  if (kind === 'jobs') return answerJobs(state, method, parts, url, body);
  if (kind === 'recipes') return answerRecipes(state, method, parts, body);
  if (kind === 'recipe-runs') {
    const found = parts[0] ? state.recipeRuns.find((one) => one.id === parts[0]) : state.recipeRuns;
    return found ? { status: 200, value: found } : notFound('Run was not found.');
  }
  if (kind === 'runs') return answerRuns(state, parts);
  if (kind === 'budget') return method === 'PUT' ? setBudget(state, body) : { status: 200, value: state.budget };
  if (kind === 'people-search') return method === 'PUT' ? setPeople(state, body) : { status: 200, value: state.people };
  if (kind !== 'connections') return notFound('Unknown operation.');
  if (!service) return { status: 200, value: state.connections };
  if (method === 'POST' && action === 'check') return check(state, service);
  if (method === 'PUT') return save(state, service, body);
  if (method === 'DELETE') return remove(state, service);
  const connection = connectionOf(state, service);
  return connection ? { status: 200, value: connection } : notFound('Service was not found.');
}
