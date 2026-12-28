import { BadGatewayException, Injectable } from '@nestjs/common';
import { mcpListingUrl, mcpRegistryOrigin } from '@ever-pinler/destinations';
import { boundedJson } from './github-reader.js';

export type ListingStatus = 'active' | 'deprecated' | 'deleted';
export interface RegistryListing {
  name: string;
  status: ListingStatus;
  url: string;
}

const officialMeta = 'io.modelcontextprotocol.registry/official';

export function mcpRegistryApiOrigin() {
  return (process.env.PINLER_MCP_REGISTRY_URL || mcpRegistryOrigin).replace(/\/+$/, '');
}

function listingStatus(body: unknown): ListingStatus {
  const meta = (body as { _meta?: Record<string, { status?: unknown }> } | null)?._meta;
  const status = meta?.[officialMeta]?.status;
  if (status === 'deprecated') return 'deprecated';
  if (status === 'deleted') return 'deleted';
  return 'active';
}

// Every call here is a GET on the public registry. Pinler never publishes: the person's agent does, with their own login.
@Injectable()
export class RegistryReader {
  async listing(name: string): Promise<RegistryListing | null> {
    const path = '/v0.1/servers/' + encodeURIComponent(name) + '/versions/latest';
    const headers = { accept: 'application/json', 'user-agent': 'EverPinler/0.1' };
    let response: Response;
    try {
      response = await fetch(mcpRegistryApiOrigin() + path, { headers, signal: AbortSignal.timeout(15000) });
    } catch {
      throw new BadGatewayException('The MCP registry could not be reached. Try again later.');
    }
    if (response.status === 404) return null;
    if (!response.ok) throw new BadGatewayException('The MCP registry returned an error for ' + name + '.');
    const status = listingStatus(await boundedJson(response));
    return { name, status, url: mcpListingUrl(name) };
  }
}
