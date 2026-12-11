#!/usr/bin/env node
// Runs the codabra binary built for this platform. npm installs it with the optional
// dependency that matches the system (@ndnci/codabra-linux-x64, -darwin-arm64, ...); the
// others are skipped.
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const platform = `${process.platform}-${process.arch}`;
const executable = process.platform === 'win32' ? 'codabra.exe' : 'codabra';

let binary;
try {
  binary = require.resolve(`@ndnci/codabra-${platform}/bin/${executable}`);
} catch {
  process.stderr.write(
    `error: no codabra binary for ${platform}: npm skipped the optional dependency ` +
      `@ndnci/codabra-${platform}, or Codabra is not built for this system.\n` +
      'Reinstall without --omit=optional, or install Codabra with\n' +
      '  curl -fsSL https://github.com/ndnci/codabra/releases/latest/download/install.sh | sh\n',
  );
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  process.stderr.write(`error: cannot run ${binary}: ${result.error.message}\n`);
  process.exit(1);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 1);
