export interface TranscriptOption {
  runId: string;
  url: string;
  title: string;
  channel: string | null;
  words: number;
  truncated: boolean;
  excludedCompetitor: string | null;
  headlineId: string | null;
}

export const transcriptCapability = 'transcript';

export function transcriptOptionPath(projectId: string, runId: string) {
  return 'projects/' + projectId + '/content/transcript-options?run=' + encodeURIComponent(runId);
}

// The channel and how much of what the video says the writer gets.
export function transcriptFacts(option: Pick<TranscriptOption, 'channel' | 'words' | 'truncated'>) {
  const facts: string[] = [];
  if (option.channel) facts.push(option.channel);
  const words = new Intl.NumberFormat('en-US').format(option.words);
  if (option.truncated) {
    facts.push('long video, the writer gets its first ' + words + ' words');
  } else {
    facts.push(words + ' words read');
  }
  return facts.join(' · ');
}
