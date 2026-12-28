import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto';
import { Injectable, ServiceUnavailableException } from '@nestjs/common';

@Injectable()
export class CredentialVault {
  private readonly key: Buffer | undefined;
  constructor() {
    const secret = process.env.PINLER_CREDENTIALS_SECRET;
    if (!secret) return;
    this.key = /^[0-9a-f]{64}$/i.test(secret) ? Buffer.from(secret, 'hex') :
      /^[a-z0-9_+/-]{43}=?$/i.test(secret) ? Buffer.from(secret, 'base64url') : undefined;
    if (this.key?.length !== 32) throw new Error('PINLER_CREDENTIALS_SECRET must encode exactly 32 random bytes.');
  }
  get available() { return this.key !== undefined; }

  seal(value: Record<string, string>, tenant: string, provider: string, purpose: string): string {
    if (!this.key) throw new ServiceUnavailableException('Credential storage requires an operator encryption key.');
    const iv = randomBytes(12);
    const cipher = createCipheriv('aes-256-gcm', this.key, iv);
    cipher.setAAD(Buffer.from(JSON.stringify([1, tenant, provider, purpose])));
    const ciphertext = Buffer.concat([cipher.update(JSON.stringify(value), 'utf8'), cipher.final()]);
    return ['v1', iv.toString('base64url'), cipher.getAuthTag().toString('base64url'), ciphertext.toString('base64url')].join('.');
  }

  open(envelope: string, tenant: string, provider: string, purpose: string): Record<string, string> {
    if (!this.key) throw new ServiceUnavailableException('Credential storage requires an operator encryption key.');
    try {
      const [version, iv, tag, body] = envelope.split('.');
      if (version !== 'v1' || !iv || !tag || !body) throw new Error();
      const decipher = createDecipheriv('aes-256-gcm', this.key, Buffer.from(iv, 'base64url'));
      decipher.setAAD(Buffer.from(JSON.stringify([1, tenant, provider, purpose])));
      decipher.setAuthTag(Buffer.from(tag, 'base64url'));
      return JSON.parse(Buffer.concat([decipher.update(Buffer.from(body, 'base64url')), decipher.final()]).toString('utf8'));
    } catch {
      throw new ServiceUnavailableException('Stored provider credentials could not be opened.');
    }
  }
}
