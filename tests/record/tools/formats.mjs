// SPDX-License-Identifier: Apache-2.0
// Values at the edge of each format. Whether a text is an address or a date is decided by a library, and two libraries
// decide differently, so the old answer for each value is recorded.

const examples = {
  uri: ['https://example.com', 'http://example.com/a b', 'HTTPS://EXAMPLE.COM/', ' https://example.com/ ', 'https://example.com:443/', 'example.com',
    '//example.com', '/page', 'https://', 'https:example.com', 'https:/example.com', 'ftp://example.com/file', 'mailto:person@example.com',
    'javascript:alert(1)', 'https://bücher.example/straße', 'https://user:word@example.com/', 'https://127.0.0.1/', 'https://[::1]/', 'https://localhost/',
    'https://example.com/%zz', 'https://exa mple.com/', 'https://example.com\\path', 'https://example..com/', 'data:text/plain,hello', ''],
  email: ['person@example.com', 'first.last+tag@example.co.uk', 'Person@Example.COM', ' person@example.com', 'person@example', 'person@localhost',
    'person@@example.com', '.person@example.com', 'per..son@example.com', 'person.@example.com', '"a b"@example.com', "o'neil@example.com",
    'person@-example.com', 'person@exam_ple.com', 'jürgen@example.com', 'person@bücher.example', 'person@[127.0.0.1]', 'person@example.c', '_a@example.com', ''],
  date: ['2026-11-02', '2024-02-29', '2026-02-29', '2026-02-30', '2026-13-01', '2026-00-10', '2026-11-00', '2026-1-2', '0000-01-01', '9999-12-31', '1900-02-29',
    '2000-02-29', '02.11.2026', '2026-11-02T00:00:00Z', ' 2026-11-02', '+002026-11-02', ''],
  'date-time': ['2026-11-02T09:30:00Z', '2026-11-02T09:30:00+01:00', '2026-11-02T09:30Z', '2026-11-02T09:30:00.123456Z', '2026-11-02T09:30:00', '2026-11-02 09:30:00Z',
    '2026-11-02t09:30:00z', '2026-11-02T24:00:00Z', '2026-11-02T09:60:00Z', '2026-11-02T09:30:60Z', '2026-02-30T09:30:00Z', '2026-11-02T09:30:00+25:00',
    '2026-11-02T09:30:00+0100', '2026-11-02T09:30:00-00:00', '2026-11-02', ''],
  uuid: ['3f2504e0-4f89-41d3-9a0c-0305e82c3301', '3F2504E0-4F89-41D3-9A0C-0305E82C3301', '0195f3a0-7c00-7000-8000-000000000000', '00000000-0000-0000-0000-000000000000',
    'ffffffff-ffff-ffff-ffff-ffffffffffff', '3f2504e0-4f89-01d3-9a0c-0305e82c3301', '3f2504e0-4f89-41d3-7a0c-0305e82c3301', '3f2504e04f8941d39a0c0305e82c3301',
    '{3f2504e0-4f89-41d3-9a0c-0305e82c3301}', ''],
};

// Objects only: the first place with a format that stands directly in an object is enough for an example.
function placesWithFormat(schema, path = []) {
  const options = (schema.anyOf ?? []).filter((option) => option.type !== 'null');
  if (options.length === 1) return placesWithFormat(options[0], path);
  if (schema.format) return [{ schema, path }];
  return Object.entries(schema.properties ?? {}).flatMap(([name, member]) => placesWithFormat(member, [...path, name]));
}

/** For each format as it stands in the schemas one place where it is used, with the values to try there. */
export function formatChecks(tools) {
  const checks = new Map();
  for (const { name, inputSchema } of tools) {
    for (const { schema, path } of placesWithFormat(inputSchema)) {
      const { description, maxLength, ...own } = schema;
      const key = JSON.stringify(own);
      if (!examples[schema.format]) throw new Error('No values for the format ' + schema.format + ' of ' + name + '.');
      if (!checks.has(key)) checks.set(key, { format: schema.format, tool: name, at: path, values: examples[schema.format] });
    }
  }
  return [...checks.values()];
}
