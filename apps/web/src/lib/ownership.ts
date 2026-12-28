export interface ProjectOwnership {
  domain: string;
  token: string;
  record: { type: 'TXT'; host: string; value: string };
  metaTag: string;
  verified: boolean;
  method: 'dns' | 'meta' | null;
  verifiedAt: string | null;
  checkedAt: string | null;
  problems: string[];
}

export function ownershipPath(projectId: string) {
  return 'projects/' + projectId + '/ownership';
}

function day(value: string) {
  return new Intl.DateTimeFormat('en-US', { dateStyle: 'medium' }).format(new Date(value));
}

// One sentence on where the proof stands, for the panel's first line.
export function ownershipSummary(ownership: ProjectOwnership) {
  if (ownership.verified && ownership.verifiedAt) {
    let proof = 'a meta tag on its home page';
    if (ownership.method === 'dns') proof = 'a DNS record';
    return 'You proved you run ' + ownership.domain + ' with ' + proof + ', on ' + day(ownership.verifiedAt) + '.';
  }
  if (ownership.checkedAt) return 'The last check, on ' + day(ownership.checkedAt) + ', found neither proof.';
  return 'Prove you run ' + ownership.domain + ' with one of these, then check.';
}
