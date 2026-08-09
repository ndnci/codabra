import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { readProjectFeatures, readProviderConfigs } from './generate';

const temporaryDirectories: string[] = [];

afterEach(() => {
  for (const directory of temporaryDirectories.splice(0)) {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

describe('readProviderConfigs', () => {
  it('discovers the project file from a nested application directory', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'codabra-config-'));
    temporaryDirectories.push(root);
    const nested = path.join(root, 'apps', 'node');
    fs.mkdirSync(path.join(root, 'config'));
    fs.mkdirSync(nested, { recursive: true });
    fs.writeFileSync(
      path.join(root, 'codabra.json'),
      JSON.stringify({ providers: [{ provider: 'node' }], features: ['comments', 'invalid'] }),
    );

    expect(readProviderConfigs(nested)).toEqual([
      { provider: 'node', orm: 'native', database: 'memory' },
    ]);
    expect(readProjectFeatures(nested)).toEqual(['comments']);
  });
});
