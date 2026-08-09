import { describe, expect, it } from 'vitest';
import { ApplicationCompiler, type ConfigSet } from '@codabra/core';
import { PurePhpRenderer } from './renderer';

const config: ConfigSet = {
  models: [{ name: 'Article', fields: { title: 'string', published: 'boolean' } }],
  routes: [
    { method: 'POST', path: '/api/articles', response: 'Article' },
    { method: 'DELETE', path: '/api/articles/:id', auth: true },
  ],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('PurePhpRenderer', () => {
  it('renders PSR-4 hexagonal layers and executable HTTP routes', () => {
    const application = new ApplicationCompiler().compile(config).application!;
    const result = new PurePhpRenderer().render(application);
    const paths = result.files.map((file) => file.path);
    const controller = result.files.find((file) => file.path === 'public/index.php')?.content;

    expect(paths).toEqual(
      expect.arrayContaining([
        'src/Domain/Model/Article.php',
        'src/Application/Port/ArticleRepository.php',
        'src/Infrastructure/Persistence/InMemoryArticleRepository.php',
        'public/index.php',
        'composer.json',
      ]),
    );
    expect(controller).toContain("'operation' => 'delete', 'model' => 'Article', 'auth' => true");
  });
});
