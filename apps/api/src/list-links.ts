// A link to a repository's front page: no file or folder after the name, only an optional .git, slash or fragment.
const repositoryLink = /https:\/\/(?:www\.)?github\.com\/([A-Za-z0-9][A-Za-z0-9-]{0,38})\/([A-Za-z0-9._-]{1,100}?)(?:\.git)?\/?(?=$|[\s)\]>"'#,])/gi;
const maxLinkedLists = 100;
// The badge nearly every list carries links to the index of lists, which takes lists, never products.
const badgeTarget = 'sindresorhus/awesome';

// Curated lists name themselves "awesome-..." almost without exception, so the name is what marks a linked repository as a list.
function namedLikeList(repo: string) {
  return /awesome/i.test(repo);
}

// The lists a list's file links to, in the order they appear, without the list itself. Pinler reads that file to prepare an
// entry anyway, so finding them costs no request of its own.
export function linkedLists(content: string, own: string) {
  const found = new Map<string, string>();
  const ownKey = own.toLowerCase();
  for (const match of content.matchAll(repositoryLink)) {
    const fullName = match[1] + '/' + match[2];
    const key = fullName.toLowerCase();
    const isList = namedLikeList(match[2]!);
    const isItself = key === ownKey;
    const isRepeat = found.has(key);
    const isBadge = key === badgeTarget;
    if (!isList || isItself || isRepeat || isBadge) continue;
    found.set(key, fullName);
    if (found.size === maxLinkedLists) break;
  }
  return [...found.values()];
}
