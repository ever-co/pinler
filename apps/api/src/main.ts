import { createApp } from './app.js';

const port = Number(process.env.PINLER_API_PORT || process.env.PORT || 4310);
if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Error('Invalid API listen port.');
const app = await createApp();
await app.listen(port, process.env.PINLER_API_HOST || '127.0.0.1');
