// SPDX-License-Identifier: Apache-2.0
// The local listings of the stand-in: the business as the person keeps it and the pages of its listings, read the way
// the server reads them. A page on city-guide.test shows another phone number and one on walled.example.com refuses to
// be read; any other page shows the business as kept. Nothing is fetched.
import type { BusinessDetails, LocalDirectory, LocalListing, LocalListings } from '@ever-pinler/runtime-api-client/api';

interface Answer {
  status: number;
  value: unknown;
}

export interface LocalState {
  business: BusinessDetails | null;
  listings: LocalListing[];
}

const readAt = '2026-12-18T09:00:00Z';
const ok = (value: unknown): Answer => ({ status: 200, value });
const refused = (status: number, message: string): Answer => ({ status, value: { message } });

const directories: LocalDirectory[] = [
  { destinationId: 'directory:local-maps', name: 'Local Maps', url: 'https://local-maps.example.com/add-a-business' },
  { destinationId: 'directory:town-pages', name: 'Town Pages', url: 'https://town-pages.example.com/add-a-business' },
];

function hostOf(url: string): string | null {
  try {
    const address = new URL(url);
    if (address.protocol !== 'https:') return null;
    return address.hostname.replace(/^www\./, '');
  } catch {
    return null;
  }
}

function listingsOf(state: LocalState): LocalListings {
  const listed = (directory: LocalDirectory) => state.listings.some((listing) => listing.site === hostOf(directory.url));
  const listings = [...state.listings].sort((first, second) => first.site.localeCompare(second.site));
  return { business: state.business, listings, toAdd: directories.filter((directory) => !listed(directory)) };
}

function read(listing: LocalListing): LocalListing {
  if (listing.site === 'walled.example.com') {
    return { ...listing, state: 'unreadable', nameSeen: null, addressSeen: null, phoneSeen: null, checkedAt: readAt };
  }
  const phoneSeen = listing.site !== 'city-guide.test';
  const state = phoneSeen ? 'matches' : 'differs';
  return { ...listing, state, nameSeen: true, addressSeen: true, phoneSeen, checkedAt: readAt };
}

function saveBusiness(state: LocalState, body: Record<string, unknown>): Answer {
  const words = (name: string) => String(body[name] ?? '').trim();
  const optional = (name: string) => words(name) || null;
  state.business = {
    name: words('name'),
    street: words('street'),
    city: words('city'),
    region: optional('region'),
    postalCode: optional('postalCode'),
    country: optional('country'),
    phone: words('phone'),
  };
  const waiting = (listing: LocalListing): LocalListing => ({ ...listing, state: 'unchecked' });
  state.listings = state.listings.map(waiting);
  return ok(listingsOf(state));
}

function addListing(state: LocalState, body: Record<string, unknown>, made: () => string): Answer {
  const url = String(body.url ?? '').trim();
  const site = hostOf(url);
  if (!site) return refused(400, 'Give the listing as an https address of its page.');
  if (!state.business) return refused(409, 'Save the name, address and phone number of the business first.');
  if (state.listings.some((listing) => listing.site === site)) {
    return refused(409, 'The business has a listing on this site already. Remove it to add another.');
  }
  const unread: LocalListing = { id: made(), site, url, state: 'unchecked', nameSeen: null, addressSeen: null, phoneSeen: null, checkedAt: null };
  state.listings.push(read(unread));
  return ok(listingsOf(state));
}

export function answerLocal(state: LocalState, method: string, part: string, body: unknown, made: () => string): Answer {
  const asked = (body ?? {}) as Record<string, unknown>;
  if (method === 'GET' && part === '') return ok(listingsOf(state));
  if (method === 'PUT' && part === '/business') return saveBusiness(state, asked);
  if (method === 'POST' && part === '') return addListing(state, asked, made);
  if (method === 'POST' && part === '/check') {
    if (!state.business) return refused(409, 'Save the name, address and phone number of the business first.');
    state.listings = state.listings.map(read);
    return ok(listingsOf(state));
  }
  if (method === 'DELETE') {
    const id = part.slice(1);
    const kept = state.listings.filter((listing) => listing.id !== id);
    if (kept.length === state.listings.length) return refused(404, 'This listing does not exist in the project.');
    state.listings = kept;
    return ok(listingsOf(state));
  }
  return refused(404, 'There is no such operation here.');
}
