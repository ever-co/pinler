// SPDX-License-Identifier: Apache-2.0
// What the old writing tools asked a model and read in its answer (spec 028). The old service runs as it is, its model
// is a server on this computer that answers with the text of the case.
import { createServer } from 'node:http';
import { namedCases } from './common.mjs';

export const writingFiles = ['apps/api/src/public-tools.service.ts', 'apps/api/src/public-tools-model.ts'];

const listed = (...ideas) => JSON.stringify({ ideas });
const good = 'Time Tracking for Small Teams: A Practical Guide';
const written = (text) => ({ choices: [{ message: { role: 'assistant', content: text } }] });
const says = (text) => ({ status: 200, body: JSON.stringify(written(text)) });

async function madeUpModel() {
  const model = { answer: undefined, request: undefined };
  const server = createServer(async (request, response) => {
    let body = '';
    for await (const piece of request) body += piece;
    const { authorization, 'content-type': type } = request.headers;
    model.request = { method: request.method, path: request.url, authorization, type, body: JSON.parse(body) };
    response.writeHead(model.answer.status, model.answer.headers ?? { 'content-type': 'application/json' });
    response.end(model.answer.body);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  model.address = 'http://127.0.0.1:' + server.address().port + '/v1/';
  model.close = () => new Promise((done) => server.close(done));
  return model;
}

const title = (input, answer) => ['titleIdeas', { tone: 'informative', ...input }, answer];
const description = (input, answer) => ['metaDescriptions', input, answer];
const texts = (output) => output?.ideas.map((idea) => idea.text);
const reads = (...expected) => (output) => JSON.stringify(texts(output)) === JSON.stringify(expected);
const reading = (text) => title({ keyword: 'time tracking' }, says(text));
const refused = (_output, error) => error === 'The writing model could not answer. Try again later.';

function requests() {
  const tones = ['informative', 'question', 'how-to', 'list', 'commercial', 'comparison'];
  return [
    ...tones.map((tone) => ['titles in the style ' + tone, title({ keyword: 'time tracking', tone }, says(listed(good)))]),
    ['titles for an audience', title({ keyword: 'suivi du temps', audience: 'petites équipes' }, says(listed(good)))],
    ['titles for an empty audience', title({ keyword: 'time tracking', audience: '' }, says(listed(good)))],
    ['descriptions of a title', description({ title: 'Time tracking guide' }, says(listed(good)))],
    ['descriptions with everything', description({ title: 'Time tracking guide', keywords: 'time, teams', summary: 'How to start.' },
      says(listed(good, 'x'.repeat(119), 'x'.repeat(120), 'x'.repeat(155), 'x'.repeat(156), 'the sixth')))],
    ['descriptions with a summary only', description({ title: 'Guide', keywords: '', summary: 'How\nto start.' }, says(listed(good)))],
  ];
}

function answers() {
  return [
    ['an object with two titles', reading(listed(good, 'Short')), reads(good, 'Short')],
    ['an object inside a block of code', reading('```json\n' + listed(good) + '\n```'), reads(good)],
    ['an object with other members and other kinds of ideas', reading('{"note":"x","ideas":["One",2,null,["Two"],{"text":"Three"},"Four"]}'), reads('One', 'Four')],
    ['an empty list', reading(listed()), reads()],
    ['a list of nothing but numbers', reading('{"ideas":[1,2]}'), reads()],
    ['an object whose ideas are no list', reading('{"ideas":"One"}'), reads('{"ideas":"One"}')],
    ['two objects in a row are no object', reading(listed('One') + '\n' + listed('Two')), (output) => output?.ideas.length === 2],
    ['braces around words', reading('Titles {for you}\nOne'), reads('Titles {for you}', 'One')],
    ['numbered lines', reading('1. One\n2) Two\n 10.  Ten\n3 Three\n4.Four'), reads('One', 'Two', 'Ten', '3 Three', 'Four')],
    ['lines with marks', reading('- One\n* Two\n• Three\n-Four\n\n – Five'), reads('One', 'Two', 'Three', 'Four', '– Five')],
    ['a mark goes once', reading('- 1. One'), reads('1. One')],
    ['quotes at both ends', reading('"One"\n\'Two\'\n“Three”\n""Four""\n1. "Five"\n "Six"'), reads('One', 'Two', 'Three', 'Four', 'Five', '"Six')],
    ['quotes inside stay', reading('The "best" guide\n"Best" guide'), reads('The "best" guide', 'Best" guide')],
    ['a line that ends in a carriage return', reading('"One"\r\nTwo\r\n'), reads('One"', 'Two')],
    ['spaces of every kind become one', reading(listed('One  two\tthree\u00a0\u2003four\nfive ')), reads('One two three four five')],
    ['a repeated idea counts once in any case', reading(listed('One', 'ONE', ' one ', 'Éclair', 'éclair', 'Two')), reads('One', 'Éclair', 'Two')],
    ['300 characters are kept and 301 are not', reading(listed('x'.repeat(300), 'y'.repeat(301), 'z')), (output) => output?.ideas.length === 2],
    ['an emoji counts as two characters', reading(listed('😀'.repeat(15), '😀'.repeat(151))), (output) => output?.ideas[0].length === 30],
    ['at most eight titles', reading(listed(...Array.from({ length: 12 }, (_, index) => 'Title ' + index))), (output) => output?.ideas.length === 8],
    ['the edges of the range', reading(listed('a'.repeat(29), 'b'.repeat(30), 'c'.repeat(60), 'd'.repeat(61))),
      (output) => output?.ideas.map((idea) => idea.fits).join() === 'false,true,true,false'],
    ['only marks and quotes', reading('- \n""\n1.'), reads()],
  ];
}

function failures() {
  const asked = (answer) => title({ keyword: 'time tracking' }, answer);
  return [
    ['a model that is broken', asked({ status: 500, body: '{}' }), refused],
    ['a key the model refuses', asked({ status: 401, body: '{}' }), refused],
    ['a redirect', asked({ status: 302, headers: { location: '/v2' }, body: '' }), refused],
    ['an answer that is no JSON', asked({ status: 200, body: '<p>Hello</p>' }), refused],
    ['an answer without choices', asked({ status: 200, body: '{}' }), refused],
    ['an answer with no choice', asked({ status: 200, body: '{"choices":[]}' }), refused],
    ['a choice without a message', asked({ status: 200, body: '{"choices":[{}]}' }), refused],
    ['a message that is no text', asked({ status: 200, body: '{"choices":[{"message":{"content":["One"]}}]}' }), refused],
    ['a message of spaces', asked(says(' \n ')), refused],
    ['only the first choice counts', asked({ status: 200, body: JSON.stringify({ choices: [...written('One').choices, ...written('Two').choices] }) }), reads('One')],
  ];
}

export default async function writing(tools) {
  const { PublicToolsService } = await tools.old('apps/api/dist/public-tools.service.js');
  const model = await madeUpModel();
  const before = { ...process.env };
  Object.assign(process.env, {
    PINLER_PUBLIC_TOOLS_MODEL_URL: model.address,
    PINLER_PUBLIC_TOOLS_MODEL: 'writer',
    PINLER_PUBLIC_TOOLS_MODEL_KEY: 'made-up-key',
  });
  const run = (tool, input, answer) => {
    model.answer = answer;
    model.request = undefined;
    return new PublicToolsService()[tool]('a caller', input);
  };
  try {
    return await namedCases(tools, 'writing', writingFiles, run, [...requests(), ...answers(), ...failures()], undefined, () => ({ request: model.request }));
  } finally {
    process.env = before;
    await model.close();
  }
}
