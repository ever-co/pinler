import type { PreparedChange, Problem } from './prepare.js';
import { githubRepository, type EntryProfile } from './render.js';

export const mcpRegistryOrigin = 'https://registry.modelcontextprotocol.io';
const serverSchema = 'https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json';
export const registryDescriptionMaxLength = 100;

// The name the registry gives a server whose owner proves the namespace by signing in with GitHub.
export function mcpServerName(repositoryUrl: string | null) {
  const repository = githubRepository(repositoryUrl);
  if (!repository) return null;
  return 'io.github.' + repository.owner + '/' + repository.repo;
}

export function mcpListingUrl(name: string) {
  return mcpRegistryOrigin + '/v0.1/servers/' + encodeURIComponent(name) + '/versions/latest';
}

// The fields of server.json that follow from the profile. The version, packages and remotes come from the server's own
// release, so the person's agent keeps them from the file it generates in the repository.
export function mcpRegistryChange(profile: EntryProfile, entry: string | null, exists: boolean, problems: Problem[]) {
  const description = entry ?? profile.summary;
  if (/[\r\n]/.test(description)) problems.push({ code: 'invalid-entry', message: 'Keep the description on one line.' });
  if (description.length > registryDescriptionMaxLength) {
    problems.push({ code: 'entry-too-long',
      message: 'The registry takes descriptions up to ' + registryDescriptionMaxLength + ' characters. Shorten the entry before approving it.' });
  }
  const change: Partial<PreparedChange> = { entry: description, file: 'server.json' };
  const repository = githubRepository(profile.repositoryUrl);
  const name = mcpServerName(profile.repositoryUrl);
  if (!repository || !name) {
    problems.push({ code: 'missing-field', message: 'Add the GitHub repository of the server to the profile. '
      + 'The registry names the server after it, as io.github.<owner>/<repository>.' });
    return change;
  }
  if (exists) {
    problems.push({ code: 'duplicate', message: 'The registry already lists ' + name + '. Publish a new version from the server\'s own release.' });
  }
  const fields: Record<string, unknown> = { $schema: serverSchema, name, description,
    repository: { url: 'https://github.com/' + repository.owner + '/' + repository.repo, source: 'github' } };
  if (profile.websiteUrl) fields.websiteUrl = profile.websiteUrl;
  change.content = JSON.stringify(fields, null, 2) + '\n';
  change.registry = { api: 'mcp-registry', name };
  return change;
}
