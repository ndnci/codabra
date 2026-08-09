import { describe, expect, it } from 'vitest';
import type { ConfigSet } from '../types';
import { expandBuiltInFeatures } from './BuiltInFeatures';

const emptyConfig = (): ConfigSet => ({
  models: [],
  routes: [],
  views: [],
  functions: [],
  events: [],
  voters: [],
});

describe('expandBuiltInFeatures', () => {
  it('adds the comments aggregate and CRUD routes', () => {
    const expanded = expandBuiltInFeatures({ ...emptyConfig(), features: ['comments'] });

    expect(expanded.models.map((model) => model.name)).toContain('Comment');
    expect(expanded.routes.map((route) => `${route.method} ${route.path}`)).toEqual(
      expect.arrayContaining([
        'GET /api/comments',
        'POST /api/comments',
        'GET /api/comments/:id',
        'DELETE /api/comments/:id',
      ]),
    );
  });

  it('resolves admin dependencies and preserves explicit account fields', () => {
    const config = emptyConfig();
    config.features = ['admin'];
    config.models.push({ name: 'Account', fields: { displayName: 'string' } });
    const expanded = expandBuiltInFeatures(config);
    const account = expanded.models.find((model) => model.name === 'Account');

    expect(expanded.features).toEqual(['auth', 'admin']);
    expect(account?.fields).toMatchObject({ displayName: 'string', email: { type: 'string' } });
    expect(expanded.routes.some((route) => route.path === '/api/admin/accounts')).toBe(true);
  });
});
