export type { Provider, ProviderRegistryEntry } from './types';

// Next.js provider
export { NextjsProviderV16, createNextjsProvider, nextjsVersions } from './nextjs/v16';
export { nextjsRegistryEntry } from './nextjs';
export { NextjsRenderer } from './nextjs/renderer';
export { NodeExpressProvider, nodeRegistryEntry } from './node';
export { NodeExpressRenderer } from './node/renderer';
export { PurePhpProvider, phpRegistryEntry } from './php';
export { PurePhpRenderer } from './php/renderer';
export { GoProvider, goRegistryEntry } from './go';
export { GoRenderer } from './go/renderer';
export { SymfonyProvider, symfonyRegistryEntry } from './symfony';
export { SymfonyRenderer } from './symfony/renderer';

// ─────────────────────────────────────────────
// Provider registry
// ─────────────────────────────────────────────
import { nextjsRegistryEntry } from './nextjs';
import { nodeRegistryEntry } from './node';
import { phpRegistryEntry } from './php';
import { goRegistryEntry } from './go';
import { symfonyRegistryEntry } from './symfony';
import type { ProviderRegistryEntry } from './types';

/**
 * All registered providers.
 * To add a new provider: create its package, implement the Provider interface,
 * register a ProviderRegistryEntry here.
 */
export const providerRegistry: ProviderRegistryEntry[] = [
  nextjsRegistryEntry,
  nodeRegistryEntry,
  phpRegistryEntry,
  goRegistryEntry,
  symfonyRegistryEntry,
];

/**
 * Look up a provider by name.
 */
export function getProvider(name: string): ProviderRegistryEntry {
  const entry = providerRegistry.find((p) => p.name === name);
  if (!entry) {
    const names = providerRegistry.map((p) => p.name).join(', ');
    throw new Error(`Unknown provider "${name}". Available: ${names}`);
  }
  return entry;
}
