// Tests and the local bench read outside pages from a stand-in server named by an environment variable, keeping the
// recorded path. When the variable is unset the caller reads the real page.
export function standInPages(variable: string) {
  const origin = process.env[variable];
  if (!origin) return undefined;
  const base = origin.replace(/\/+$/, '');
  return async (url: URL) => {
    const response = await fetch(base + url.pathname + url.search, { redirect: 'manual' });
    return { status: response.status, body: await response.text(), headers: response.headers };
  };
}
