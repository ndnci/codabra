import { describe, expect, it } from 'vitest';
import { ApplicationCompiler, type ConfigSet } from '@codabra/core';
import { SymfonyRenderer } from './renderer';

const config: ConfigSet = {
  models: [{ name: 'User', fields: { email: 'string' } }],
  routes: [
    { method: 'GET', path: '/api/users', response: 'User[]' },
    { method: 'DELETE', path: '/api/users/:id', auth: true },
  ],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('SymfonyRenderer', () => {
  it('reuses PHP domain ports and adds Symfony HTTP adapters', () => {
    const application = new ApplicationCompiler().compile(config).application!;
    const result = new SymfonyRenderer().render(application);
    const paths = result.files.map((file) => file.path);
    const controller = result.files.find((file) => file.path.endsWith('Controller.php'))?.content;

    expect(paths).toEqual(
      expect.arrayContaining([
        'src/Domain/Model/User.php',
        'src/Application/Port/UserRepository.php',
        'src/Infrastructure/Persistence/InMemoryUserRepository.php',
        'src/Infrastructure/Http/UserController.php',
        'config/services.yaml',
      ]),
    );
    expect(controller).toContain("#[Route('/api/users/{id}', methods: ['DELETE'])]");
    expect(controller).toContain("return $this->json(['error' => 'Unauthorized'], 401)");
  });
});
