import { describe, expect, it } from 'vitest';
import { ApplicationCompiler, type ConfigSet } from '@codabra/core';
import { NodeExpressRenderer } from './renderer';

const config: ConfigSet = {
  models: [{ name: 'User', fields: { email: 'string' } }],
  routes: [
    { method: 'GET', path: '/api/users', response: 'User[]' },
    { method: 'DELETE', path: '/api/users/:id', params: { id: 'uuid' }, auth: true },
  ],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('NodeExpressRenderer', () => {
  it('renders hexagonal layers and CRUD routes from the canonical model', () => {
    const application = new ApplicationCompiler().compile(config).application!;
    const result = new NodeExpressRenderer().render(application);
    const paths = result.files.map((file) => file.path);
    const router = result.files.find((file) => file.path.endsWith('router.ts'))?.content;

    expect(paths).toEqual(
      expect.arrayContaining([
        'src/domain/User.ts',
        'src/application/ports/UserRepository.ts',
        'src/infrastructure/persistence/InMemoryUserRepository.ts',
        'src/interfaces/http/router.ts',
      ]),
    );
    expect(router).toContain("router.get('/users'");
    expect(router).toContain("router.delete('/users/:id', requireAuthentication");
    expect(router).toContain('userRepository.delete(request.params.id)');
  });
});
