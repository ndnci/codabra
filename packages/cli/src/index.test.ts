import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { createCli } from './index';
import { getCliVersion } from './version';

const packagePath = fileURLToPath(new URL('../package.json', import.meta.url));
const packageVersion = (JSON.parse(readFileSync(packagePath, 'utf8')) as { version: string })
  .version;

describe('Codabra CLI', () => {
  it('uses the published package version', () => {
    expect(getCliVersion()).toBe(packageVersion);
    expect(createCli().version()).toBe(packageVersion);
  });

  it('registers the commands exposed by the codabra binary', () => {
    const commandNames = createCli().commands.map((command) => command.name());

    expect(commandNames).toEqual(
      expect.arrayContaining([
        'generate',
        'validate',
        'dev',
        'build',
        'upgrade',
        'add-provider',
        'db',
        'create',
      ]),
    );
  });
});
