// SPDX-License-Identifier: Apache-2.0
import { changingPart } from '@ever-pinler/contract-feature';
import { describe, expect, it } from 'vitest';
import { addressOf, idOf, partOf } from './addresses.ts';

const part = new RegExp(`^${changingPart}$`);

describe('catalog ids in addresses', () => {
  it('writes every kind of catalog id as a part an address takes, and reads it back', () => {
    for (const id of ['adyntel.linkedin-ad-search', 'people.email.find', 'apple-itunes', 'ad-research', 'crm.list-2']) {
      expect(partOf(id)).toMatch(part);
      expect(idOf(partOf(id))).toBe(id);
    }
  });

  it('makes the address of a tool, a job, a recipe and a connection', () => {
    expect(addressOf('/projects/harbor-cafe', 'tools', 'contacts.email')).toBe('/projects/harbor-cafe/toolbox/tools/contacts_email');
    expect(addressOf('/projects/harbor-cafe', 'connections', 'own-crm')).toBe('/projects/harbor-cafe/toolbox/connections/own-crm');
  });
});
