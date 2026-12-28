// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { providerDestination, returnPath, signedInDestination } from './account.ts';
import { identityTexts } from './texts/texts.ts';

beforeAll(() => identityTexts.load());

const at = (address: string) => new URL(address) as unknown as Location;

test('the address to come back to keeps the page and drops what a sign-in left in it', () => {
  const back = returnPath(at('https://pinler.example.com/projects/a/runs?from=mail&code=c&state=s&token=t#brief-2'));
  expect(back).toBe('/projects/a/runs?from=mail#brief-2');
  const failed = returnPath(at('https://pinler.example.com/?error=sign_in_failed&error_description=x&authError=1'));
  expect(failed).toBe('/');
});

test('the door from the website leads into the workspace', () => {
  expect(signedInDestination(at('https://pinler.example.com/account/sign-in?mode=signup'))).toBe('/');
  expect(signedInDestination(at('https://pinler.example.com/projects/a'))).toBe('/projects/a');
});

test('a browser goes only to a provider over https, or over http on this computer', () => {
  const origin = 'https://pinler.example.com';
  expect(providerDestination('https://id.example.test/authorize?a=1', origin)).toBe('https://id.example.test/authorize?a=1');
  expect(providerDestination('http://localhost:3000/authorize', origin)).toBe('http://localhost:3000/authorize');
  const invalid = 'The sign-in provider returned an invalid address.';
  expect(() => providerDestination('http://id.example.test/authorize', origin)).toThrow(invalid);
  expect(() => providerDestination('https://ana:secret@id.example.test/', origin)).toThrow(invalid);
  expect(() => providerDestination('ftp://id.example.test/', origin)).toThrow(invalid);
  expect(() => providerDestination(undefined, origin)).toThrow('The sign-in provider is unavailable.');
});
