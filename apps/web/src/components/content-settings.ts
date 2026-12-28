'use client';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentSettings } from '../lib/content';

export function contentSettingsPath(projectId: string) {
  return 'projects/' + projectId + '/content/settings';
}

export function useContentSettings(projectId: string) {
  return useQuery({
    queryKey: ['content-settings', projectId],
    queryFn: ({ signal }) => research<ContentSettings>(contentSettingsPath(projectId), 'GET', undefined, undefined, signal)
  });
}
