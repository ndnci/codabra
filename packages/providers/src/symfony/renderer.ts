import type {
  ApplicationDefinition,
  ApplicationEndpoint,
  ApplicationModel,
  GeneratedFile,
  RenderResult,
  TargetRenderer,
} from '@codabra/core';
import { camelCase, generatedHeader } from '../shared/generate';
import {
  renderPhpModel,
  renderPhpRepositoryAdapter,
  renderPhpRepositoryPort,
} from '../php/renderer';

function symfonyPath(path: string): string {
  return path.replace(/:([A-Za-z_][A-Za-z0-9_]*)/g, '{$1}');
}

function endpointMethod(endpoint: ApplicationEndpoint): string {
  const operation = endpoint.operation;
  const model = 'model' in operation ? operation.model : 'Custom';
  const repository = `${camelCase(model)}Repository`;
  const dynamic = endpoint.path.includes(':');
  const args = `Request $request${dynamic ? ', string $id' : ''}`;
  const auth = endpoint.requiresAuthentication
    ? `        if (!str_starts_with($request->headers->get('Authorization', ''), 'Bearer ')) {\n            return $this->json(['error' => 'Unauthorized'], 401);\n        }\n`
    : '';
  const handlers: Record<string, string> = {
    list: `return $this->json($this->${repository}->all());`,
    get: `$record = $this->${repository}->find($id);\n        return $record === null ? $this->json(['error' => 'Not found'], 404) : $this->json($record);`,
    create: `$record = $this->${repository}->create($request->toArray());\n        return $this->json($record, 201);`,
    update: `$record = $this->${repository}->update($id, $request->toArray());\n        return $record === null ? $this->json(['error' => 'Not found'], 404) : $this->json($record);`,
    delete: `return $this->${repository}->delete($id)\n            ? new Response(status: Response::HTTP_NO_CONTENT)\n            : $this->json(['error' => 'Not found'], 404);`,
    custom: `return $this->json(['error' => 'Custom function adapter required'], 501);`,
    redirect: `return $this->redirect('${operation.kind === 'redirect' ? operation.destination : '/'}');`,
  };
  return `    #[Route('${symfonyPath(endpoint.path)}', methods: ['${endpoint.method}'])]\n    public function ${operation.kind}(${args}): Response\n    {\n${auth}        ${handlers[operation.kind]}\n    }`;
}

function renderController(
  model: ApplicationModel,
  endpoints: ApplicationEndpoint[],
): GeneratedFile {
  const repository = `${camelCase(model.name)}Repository`;
  const methods = endpoints.map(endpointMethod).join('\n\n');
  return {
    path: `src/Infrastructure/Http/${model.name}Controller.php`,
    content: `<?php\n\ndeclare(strict_types=1);\n\nnamespace App\\Infrastructure\\Http;\n\nuse App\\Application\\Port\\${model.name}Repository;\nuse Symfony\\Bundle\\FrameworkBundle\\Controller\\AbstractController;\nuse Symfony\\Component\\HttpFoundation\\Request;\nuse Symfony\\Component\\HttpFoundation\\Response;\nuse Symfony\\Component\\Routing\\Attribute\\Route;\n\n${generatedHeader('//')}\nfinal class ${model.name}Controller extends AbstractController\n{\n    public function __construct(private readonly ${model.name}Repository $${repository}) {}\n\n${methods}\n}\n`,
  };
}

function renderServices(models: ApplicationModel[]): GeneratedFile {
  const aliases = models
    .map(
      (model) =>
        `  App\\Application\\Port\\${model.name}Repository: '@App\\Infrastructure\\Persistence\\InMemory${model.name}Repository'`,
    )
    .join('\n');
  return {
    path: 'config/services.yaml',
    content: `services:\n  _defaults:\n    autowire: true\n    autoconfigure: true\n\n  App\\:\n    resource: '../src/'\n\n${aliases}\n`,
  };
}

export class SymfonyRenderer implements TargetRenderer {
  readonly target = 'symfony';

  render(application: ApplicationDefinition): RenderResult {
    const files: GeneratedFile[] = [];
    const warnings: string[] = [];

    for (const model of application.models) {
      const endpoints = application.endpoints.filter(
        (endpoint) => 'model' in endpoint.operation && endpoint.operation.model === model.name,
      );
      files.push(
        renderPhpModel(model),
        renderPhpRepositoryPort(model),
        renderPhpRepositoryAdapter(model),
        renderController(model, endpoints),
      );
    }
    files.push(renderServices(application.models));

    if (application.endpoints.some((endpoint) => !('model' in endpoint.operation))) {
      warnings.push('Custom and redirect routes require a Symfony application adapter.');
    }
    if (application.views.length > 0) {
      warnings.push('Symfony is currently an API target; declarative views were not rendered.');
    }
    return { files, warnings };
  }
}
