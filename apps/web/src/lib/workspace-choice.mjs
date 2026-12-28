// The workspace a signed-in person chose in the sidebar. Without it they work in their own.
export const workspaceCookie = 'pinler_workspace';
export const workspaceCookieSeconds = 180 * 24 * 60 * 60;
const workspaceName = /^(user:[A-Za-z0-9-]{16,64}|[a-z0-9][a-z0-9-]{0,79})$/;

export function isWorkspaceName(value) {
  return typeof value === 'string' && workspaceName.test(value);
}

export function chosenWorkspace(value) {
  if (isWorkspaceName(value)) return value;
  return undefined;
}
