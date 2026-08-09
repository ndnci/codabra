import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

interface PackageMetadata {
  version?: unknown;
}

/** Reads the installed package version so the CLI cannot drift from package.json. */
export function getCliVersion(): string {
  const packagePath = fileURLToPath(new URL('../package.json', import.meta.url));
  const metadata = JSON.parse(readFileSync(packagePath, 'utf8')) as PackageMetadata;

  if (typeof metadata.version !== 'string' || metadata.version.length === 0) {
    throw new Error(`Missing CLI version in ${packagePath}`);
  }

  return metadata.version;
}
