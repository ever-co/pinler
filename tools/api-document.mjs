// SPDX-License-Identifier: Apache-2.0
// Finds an operation in an API document, whatever its path parameters are called.

const isParameter = (segment) => segment.startsWith('{') && segment.endsWith('}');
const segmentsOf = (path) => path.split('/');
const form = (path) => segmentsOf(path).map((segment) => (isParameter(segment) ? '{}' : segment)).join('/');

export function resolve(document, value) {
  let found = value;
  while (found?.$ref) {
    const reference = found.$ref;
    if (!reference.startsWith('#/')) throw new Error('The document points outside itself: ' + reference);
    const names = reference.slice(2).split('/').map((name) => name.replaceAll('~1', '/').replaceAll('~0', '~'));
    found = names.reduce((part, name) => part?.[name], document);
    if (found === undefined) throw new Error('The document points at nothing: ' + reference);
  }
  return found;
}

function operationAt(document, template, method) {
  const item = document.paths[template];
  const { [method]: operation, parameters = [] } = item;
  if (!operation) return undefined;
  const own = (operation.parameters ?? []).map((parameter) => resolve(document, parameter));
  const isReplaced = ({ name, in: place }) => own.some((parameter) => parameter.name === name && parameter.in === place);
  const shared = parameters.map((parameter) => resolve(document, parameter)).filter((parameter) => !isReplaced(parameter));
  return { template, operation, parameters: [...shared, ...own] };
}

// The operation for a path written as a template, as the tables in port/ have it.
export function operationOfTemplate(document, method, path) {
  const template = Object.keys(document.paths ?? {}).find((known) => form(known) === form(path));
  return template && operationAt(document, template, method.toLowerCase());
}

const fits = (template, segments) => {
  const wanted = segmentsOf(template);
  if (wanted.length !== segments.length) return false;
  return wanted.every((segment, at) => segment === segments[at] || (isParameter(segment) && segments[at] !== ''));
};

// The operation a request goes to: of several that fit, the one with the fewest parameters.
export function operationOfRequest(document, method, path) {
  const segments = segmentsOf(path);
  const parameterCount = (template) => segmentsOf(template).filter(isParameter).length;
  const templates = Object.keys(document.paths ?? {}).filter((template) => fits(template, segments));
  const found = templates.sort((left, right) => parameterCount(left) - parameterCount(right))
    .map((template) => operationAt(document, template, method.toLowerCase())).find(Boolean);
  if (!found) return undefined;
  const names = segmentsOf(found.template);
  const values = Object.fromEntries(names.flatMap((name, at) => (isParameter(name) ? [[name.slice(1, -1), segments[at]]] : [])));
  return { ...found, values };
}

