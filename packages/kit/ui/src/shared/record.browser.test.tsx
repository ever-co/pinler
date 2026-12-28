// SPDX-License-Identifier: Apache-2.0
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, beforeAll, describe, expect, test } from 'vitest';
import { kitTexts, RecordCard, RecordCards, RecordHead, type RecordProps, RecordRow, RecordRows, Status } from '../index.ts';
import { firstLetters } from './record.tsx';

beforeAll(() => kitTexts.load());
afterEach(cleanup);

const person: RecordProps = {
  kind: 'person',
  name: 'Ines Duarte',
  href: '/people/1',
  about: 'Halden Clinics',
  always: { maySend: 'Do not write', origin: 'Sign-up form' },
  facts: [{ label: 'Score', value: '82 of 100', from: 'People' }],
};

const forms = {
  row: (record: RecordProps) => (
    <RecordRows label="People">
      <RecordRow {...record} />
    </RecordRows>
  ),
  card: (record: RecordProps) => (
    <RecordCards label="People">
      <RecordCard {...record} />
    </RecordCards>
  ),
  head: (record: RecordProps) => <RecordHead {...record} />,
};

describe.each(Object.entries(forms))('the %s of a record', (_, form) => {
  test('says what the kind is never shown without, and the facts of others with their source', () => {
    const { container } = render(() => form(person));
    const lines = [...container.querySelectorAll('p')].map((line) => line.textContent);
    expect(lines).toEqual(expect.arrayContaining(['Halden Clinics', 'Do not write', 'Sign-up form']));
    expect(container.querySelector('dt')?.textContent).toBe('Score');
    expect(container.querySelector('dd')?.textContent).toBe('82 of 100People');
  });

  test('leaves no empty place where nobody knows a fact and nothing can be done', () => {
    const { container } = render(() => form({ kind: 'company', name: 'Halden Clinics', facts: [] }));
    expect(container.querySelector('dl, button')).toBeNull();
    expect(container.querySelector('[data-record="company"]')?.children.length).toBeLessThanOrEqual(2);
  });

  test('says that a result was not measured, in place of 0', () => {
    const { container } = render(() => form({ kind: 'result', name: 'Clicks', always: { value: null, base: 'of 214 people' } }));
    expect(container.textContent).toContain('Not measured');
    expect(container.textContent).not.toContain('214');
  });

  test('has its state and its one action', () => {
    const { getByRole, getByText } = render(() =>
      form({
        kind: 'campaign',
        name: 'Winter trials',
        always: { goal: '40 trials' },
        state: <Status status="running" label="Sending" />,
        action: <button type="button">Pause</button>,
      }),
    );
    expect(getByText('Sending').className).toContain('status-running');
    expect(getByRole('button').textContent).toBe('Pause');
  });
});

test('a record leads to its page from a row and from a card, and its head is the page', () => {
  const linksOf = (form: (record: RecordProps) => unknown) => {
    const { container } = render(() => form(person) as Element);
    const links = [...container.querySelectorAll('a')].map((link) => link.getAttribute('href'));
    cleanup();
    return links;
  };
  expect(linksOf(forms.row)).toEqual(['/people/1']);
  expect(linksOf(forms.card)).toEqual(['/people/1']);
  expect(linksOf(forms.head)).toEqual([]);
});

test('the places for facts start at the same line in every row of a list', async () => {
  const { container } = render(() => (
    <div style={{ width: '1000px' }}>
      <RecordRows label="People">
        <RecordRow {...person} action={<button type="button">Answer</button>} />
        <RecordRow {...person} action={<button type="button">Read the whole of it</button>} />
        <RecordRow {...person} />
      </RecordRows>
    </div>
  ));
  await expect.poll(() => new Set([...container.querySelectorAll('dl')].map((facts) => facts.getBoundingClientRect().left)).size).toBe(1);
});

test('the mark of a person or a company has the first letters of the first and the last word', () => {
  expect(firstLetters('Ines Duarte')).toBe('ID');
  expect(firstLetters('Maria del Carmen Ruiz')).toBe('MR');
  expect(firstLetters('quillport')).toBe('Q');
  expect(firstLetters('Nord & (Süd)')).toBe('N');
  expect(firstLetters('Émile Ügür')).toBe('ÉÜ');
  expect(firstLetters('&')).toBe('');
});
