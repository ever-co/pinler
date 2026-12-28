// SPDX-License-Identifier: Apache-2.0
// The sidebar of the held edition: the public one, with each held page where it will stand once it is published.
const { guide } = require('../sidebars.cjs');

// The held pages by the category they join. A category the public sidebar does not have is added at the end.
const HELD = [
  { category: 'Getting started', pages: ['company-certificates'] },
  { category: 'Research', pages: ['crawler'] },
  { category: 'Content', pages: ['content-writing', 'content-mini-tools'] },
  { category: 'Integrations', pages: ['command-line'] },
  { category: 'Toolbox', pages: ['toolbox', 'toolbox-budgets', 'toolbox-connections', 'people-search'] },
  { category: 'Reference', pages: ['reference/api', 'reference/audit-rules', 'reference/tools'] }
];

function withHeld(items) {
  const sidebar = structuredClone(items);
  for (const { category, pages } of HELD) {
    const found = sidebar.find((item) => item.type === 'category' && item.label === category);
    if (found) found.items.push(...pages);
    else sidebar.push({ type: 'category', label: category, collapsed: false, items: pages });
  }
  return sidebar;
}

module.exports = { guide: withHeld(guide) };
