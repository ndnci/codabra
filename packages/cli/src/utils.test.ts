import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { findAppDir } from './utils';

const temporaryDirectories: string[] = [];

afterEach(() => {
  for (const directory of temporaryDirectories.splice(0)) {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

describe('findAppDir', () => {
  it('never falls back to the Next.js app for a different target', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'codabra-app-dir-'));
    temporaryDirectories.push(root);
    fs.mkdirSync(path.join(root, 'config'));
    fs.mkdirSync(path.join(root, 'apps', 'web'), { recursive: true });

    expect(findAppDir(root, 'node')).toBe(path.join(root, 'apps', 'node'));
    expect(findAppDir(root, 'nextjs')).toBe(path.join(root, 'apps', 'web'));
  });
});
