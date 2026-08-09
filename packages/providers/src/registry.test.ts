import { describe, expect, it } from 'vitest';
import { providerRegistry } from './index';

describe('provider registry', () => {
  it('exposes every supported target and its persistence capability', () => {
    const capabilities = Object.fromEntries(
      providerRegistry.map((entry) => [entry.name, entry.create().persistence]),
    );

    expect(capabilities).toEqual({
      nextjs: 'codabra-orm',
      node: 'provider-native',
      php: 'provider-native',
      go: 'provider-native',
      symfony: 'provider-native',
    });
  });
});
