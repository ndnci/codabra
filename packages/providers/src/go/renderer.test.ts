import { describe, expect, it } from 'vitest';
import { ApplicationCompiler, type ConfigSet } from '@codabra/core';
import { GoRenderer } from './renderer';

const config: ConfigSet = {
  models: [{ name: 'User', fields: { email: 'string' } }],
  routes: [
    { method: 'GET', path: '/api/users', response: 'User[]' },
    { method: 'GET', path: '/api/users/:id', response: 'User', auth: true },
  ],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('GoRenderer', () => {
  it('renders standard-library HTTP and hexagonal packages', () => {
    const application = new ApplicationCompiler().compile(config).application!;
    const result = new GoRenderer().render(application);
    const paths = result.files.map((file) => file.path);
    const router = result.files.find((file) => file.path.endsWith('router.go'))?.content;
    const main = result.files.find((file) => file.path === 'cmd/api/main.go')?.content;

    expect(paths).toEqual(
      expect.arrayContaining([
        'internal/domain/user.go',
        'internal/application/ports/user_repository.go',
        'internal/infrastructure/memory/user_repository.go',
        'internal/interfaces/httpapi/router.go',
        'cmd/api/main.go',
        'go.mod',
      ]),
    );
    expect(router).toContain('mux.Handle("GET /api/users/{id}", requireAuthentication(getUser))');
    expect(main).toContain('port := os.Getenv("PORT")');
    expect(main).toContain('http.ListenAndServe(":"+port, httpapi.Router())');
  });
});
