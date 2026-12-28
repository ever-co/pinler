import { loadDestinations } from './catalog.js';

// Contributors run this before proposing a playbook change. It fails on the first invalid or conflicting file.
const playbooks = loadDestinations();
const count = (key: 'kind' | 'automation') => {
  const totals = new Map<string, number>();
  for (const playbook of playbooks) totals.set(playbook[key], (totals.get(playbook[key]) ?? 0) + 1);
  return [...totals].map(([name, total]) => name + ' ' + total).join(', ');
};
console.log(playbooks.length + ' destinations valid. By kind: ' + count('kind') + '. By route: ' + count('automation') + '.');
