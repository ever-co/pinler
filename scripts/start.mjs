import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';
const root = fileURLToPath(new URL('../', import.meta.url));
process.loadEnvFile(resolve(root, '.env'));
if (process.env.PINLER_PROVIDER_ENV_FILE) process.loadEnvFile(process.env.PINLER_PROVIDER_ENV_FILE);
const services = [
  { name: 'API', entry: ['apps/api/dist/main.js'] },
  { name: 'MCP', entry: ['apps/mcp/dist/main.js'] },
  {
    name: 'Web',
    entry: ['apps/web/node_modules/next/dist/bin/next', 'start', 'apps/web', '-H', '127.0.0.1', '-p', '4311'],
  },
];
const children = new Set();
const systemEnvironment = Object.fromEntries(
  Object.entries(process.env).filter(([name]) =>
    /^(path|systemroot|comspec|temp|tmp|tmpdir|home|userprofile|localappdata|appdata|lang|lc_all|tz|node_extra_ca_certs|next_telemetry_disabled)$/i.test(
      name,
    ),
  ),
);
function serviceEnvironment(name) {
  if (name === 'API')
    return { ...process.env, PINLER_DATA_DIR: process.env.PINLER_DATA_DIR || resolve(root, '.pinler/data') };
  const allowed =
    name === 'Web'
      ? ['PINLER_API_URL', 'PINLER_PUBLIC_URL', 'PINLER_WEB_SESSION_SECRET', 'PINLER_CHAT_MODELS', 'PINLER_CHAT_WORKSPACES']
      : [
          'PINLER_API_URL',
          'PINLER_MCP_HOST',
          'PINLER_MCP_PORT',
          'PINLER_MCP_ORIGINS',
          'PINLER_PUBLIC_URL',
          'PINLER_MCP_PUBLIC_URL',
          'PINLER_MCP_OIDC_ISSUER',
          'PINLER_MCP_JWKS_URL',
          'PINLER_MCP_OIDC_BINDINGS',
        ];
  return {
    ...systemEnvironment,
    ...Object.fromEntries(
      allowed.filter((key) => process.env[key] !== undefined).map((key) => [key, process.env[key]]),
    ),
  };
}
let stopping = false;
function stop(code) {
  if (stopping) return;
  stopping = true;
  for (const child of children) child.kill('SIGTERM');
  process.exitCode = code;
}
for (const service of services) {
  const child = spawn(process.execPath, service.entry, {
    cwd: root,
    stdio: 'inherit',
    windowsHide: true,
    env: serviceEnvironment(service.name),
  });
  children.add(child);
  child.on('error', () => {
    console.error(service.name + ' failed to start.');
    stop(1);
  });
  child.on('exit', (code) => {
    children.delete(child);
    if (!stopping) {
      console.error(service.name + ' exited.');
      stop(code || 1);
    }
  });
}
for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => stop(0));
