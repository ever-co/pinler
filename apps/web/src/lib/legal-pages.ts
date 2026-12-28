export type LegalPages = { terms?: string; privacy?: string };
type Settings = Record<string, string | undefined>;

function webAddress(value: string | undefined) {
  const address = value?.trim();
  if (!address || !URL.canParse(address)) return undefined;
  const { protocol, href } = new URL(address);
  const opensInBrowser = protocol === 'https:' || protocol === 'http:';
  if (!opensInBrowser) return undefined;
  return href;
}

// Each installation has its own Terms. There is no default, so nobody is told they agree to somebody else's.
export function legalPages(settings: Settings = process.env): LegalPages {
  return {
    terms: webAddress(settings.PINLER_TERMS_URL),
    privacy: webAddress(settings.PINLER_PRIVACY_URL)
  };
}
