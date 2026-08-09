import type {
  ApplicationDefinition,
  ApplicationEndpoint,
  ApplicationField,
  ApplicationModel,
  GeneratedFile,
  RenderResult,
  TargetRenderer,
} from '@codabra/core';
import { generatedHeader } from '../shared/generate';

const phpTypeMap: Record<string, string> = {
  string: 'string',
  uuid: 'string',
  number: 'int',
  boolean: 'bool',
  date: '\\DateTimeImmutable',
  date_now: '\\DateTimeImmutable',
};

function phpType(field: ApplicationField): string {
  if (
    field.relation?.cardinality === 'one-to-many' ||
    field.relation?.cardinality === 'many-to-many'
  ) {
    return 'array';
  }
  return phpTypeMap[field.type] ?? field.type;
}

export function renderPhpModel(model: ApplicationModel): GeneratedFile {
  const fields = [...model.fields].sort(
    (left, right) => Number(right.required) - Number(left.required),
  );
  const properties = fields
    .map((field) => {
      const type = `${field.required ? '' : '?'}${phpType(field)}`;
      const fallback = field.required ? '' : ' = null';
      return `        public ${type} $${field.name}${fallback},`;
    })
    .join('\n');
  return {
    path: `src/Domain/Model/${model.name}.php`,
    content: `<?php\n\ndeclare(strict_types=1);\n\nnamespace App\\Domain\\Model;\n\n${generatedHeader('//')}\nfinal readonly class ${model.name}\n{\n    public function __construct(\n        public string $id,\n${properties}\n    ) {}\n}\n`,
  };
}

export function renderPhpRepositoryPort(model: ApplicationModel): GeneratedFile {
  return {
    path: `src/Application/Port/${model.name}Repository.php`,
    content: `<?php\n\ndeclare(strict_types=1);\n\nnamespace App\\Application\\Port;\n\nuse App\\Domain\\Model\\${model.name};\n\n${generatedHeader('//')}\ninterface ${model.name}Repository\n{\n    /** @return list<${model.name}> */\n    public function all(): array;\n    public function find(string $id): ?${model.name};\n    /** @param array<string, mixed> $data */\n    public function create(array $data): ${model.name};\n    /** @param array<string, mixed> $data */\n    public function update(string $id, array $data): ?${model.name};\n    public function delete(string $id): bool;\n}\n`,
  };
}

function constructorArguments(model: ApplicationModel): string {
  const fields = [...model.fields].sort(
    (left, right) => Number(right.required) - Number(left.required),
  );
  return fields
    .map((field) => `            ${field.name}: $data['${field.name}'] ?? null,`)
    .join('\n');
}

export function renderPhpRepositoryAdapter(model: ApplicationModel): GeneratedFile {
  return {
    path: `src/Infrastructure/Persistence/InMemory${model.name}Repository.php`,
    content: `<?php\n\ndeclare(strict_types=1);\n\nnamespace App\\Infrastructure\\Persistence;\n\nuse App\\Application\\Port\\${model.name}Repository;\nuse App\\Domain\\Model\\${model.name};\n\n${generatedHeader('//')}\nfinal class InMemory${model.name}Repository implements ${model.name}Repository\n{\n    /** @var array<string, ${model.name}> */\n    private array $records = [];\n\n    public function all(): array { return array_values($this->records); }\n    public function find(string $id): ?${model.name} { return $this->records[$id] ?? null; }\n\n    public function create(array $data): ${model.name}\n    {\n        $record = new ${model.name}(\n            id: self::uuid(),\n${constructorArguments(model)}\n        );\n        $this->records[$record->id] = $record;\n        return $record;\n    }\n\n    public function update(string $id, array $data): ?${model.name}\n    {\n        $current = $this->find($id);\n        if ($current === null) return null;\n        $merged = array_merge(get_object_vars($current), $data);\n        $record = new ${model.name}(\n            id: $id,\n${constructorArguments(model).replaceAll('$data', '$merged')}\n        );\n        $this->records[$id] = $record;\n        return $record;\n    }\n\n    public function delete(string $id): bool\n    {\n        if (!isset($this->records[$id])) return false;\n        unset($this->records[$id]);\n        return true;\n    }\n\n    private static function uuid(): string\n    {\n        $bytes = random_bytes(16);\n        $bytes[6] = chr((ord($bytes[6]) & 0x0f) | 0x40);\n        $bytes[8] = chr((ord($bytes[8]) & 0x3f) | 0x80);\n        return vsprintf('%s%s-%s-%s-%s-%s%s%s', str_split(bin2hex($bytes), 4));\n    }\n}\n`,
  };
}

function routePattern(path: string): string {
  return path.replace(/:([A-Za-z_][A-Za-z0-9_]*)/g, '(?P<$1>[^/]+)');
}

function renderRoute(endpoint: ApplicationEndpoint): string {
  const operation = endpoint.operation;
  const model = 'model' in operation ? operation.model : null;
  return `    ['method' => '${endpoint.method}', 'pattern' => '#^${routePattern(endpoint.path)}$#', 'operation' => '${operation.kind}', 'model' => ${model ? `'${model}'` : 'null'}, 'auth' => ${endpoint.requiresAuthentication ? 'true' : 'false'}],`;
}

function renderFrontController(application: ApplicationDefinition): GeneratedFile {
  const imports = application.models
    .map((model) => `use App\\Infrastructure\\Persistence\\InMemory${model.name}Repository;`)
    .join('\n');
  const repositories = application.models
    .map((model) => `    '${model.name}' => new InMemory${model.name}Repository(),`)
    .join('\n');
  const routes = application.endpoints.map(renderRoute).join('\n');
  return {
    path: 'public/index.php',
    content: `<?php\n\ndeclare(strict_types=1);\n\nrequire dirname(__DIR__) . '/vendor/autoload.php';\n\n${imports}\n\n${generatedHeader('//')}\n$repositories = [\n${repositories}\n];\n$routes = [\n${routes}\n];\n$method = $_SERVER['REQUEST_METHOD'] ?? 'GET';\n$path = parse_url($_SERVER['REQUEST_URI'] ?? '/', PHP_URL_PATH) ?: '/';\n$body = json_decode(file_get_contents('php://input') ?: '{}', true, flags: JSON_THROW_ON_ERROR);\n\nheader('Content-Type: application/json');\nforeach ($routes as $route) {\n    if ($route['method'] !== $method || !preg_match($route['pattern'], $path, $matches)) continue;\n    if ($route['auth'] && !str_starts_with($_SERVER['HTTP_AUTHORIZATION'] ?? '', 'Bearer ')) {\n        http_response_code(401);\n        echo json_encode(['error' => 'Unauthorized'], JSON_THROW_ON_ERROR);\n        exit;\n    }\n    if ($route['model'] === null) {\n        http_response_code(501);\n        echo json_encode(['error' => 'Custom function adapter required'], JSON_THROW_ON_ERROR);\n        exit;\n    }\n    $repository = $repositories[$route['model']];\n    $id = $matches['id'] ?? '';\n    $result = match ($route['operation']) {\n        'list' => $repository->all(),\n        'get' => $repository->find($id),\n        'create' => $repository->create($body),\n        'update' => $repository->update($id, $body),\n        'delete' => $repository->delete($id),\n    };\n    if ($result === null || $result === false) http_response_code(404);\n    elseif ($route['operation'] === 'create') http_response_code(201);\n    elseif ($route['operation'] === 'delete') http_response_code(204);\n    if ($route['operation'] !== 'delete') echo json_encode($result, JSON_THROW_ON_ERROR);\n    exit;\n}\n\nhttp_response_code(404);\necho json_encode(['error' => 'Not found'], JSON_THROW_ON_ERROR);\n`,
  };
}

export class PurePhpRenderer implements TargetRenderer {
  readonly target = 'php';

  render(application: ApplicationDefinition): RenderResult {
    return {
      files: [
        ...application.models.flatMap((model) => [
          renderPhpModel(model),
          renderPhpRepositoryPort(model),
          renderPhpRepositoryAdapter(model),
        ]),
        renderFrontController(application),
        {
          path: 'composer.json',
          content: `${JSON.stringify(
            {
              name: 'codabra/php-app',
              description: 'Configuration-driven application generated by Codabra',
              license: 'proprietary',
              type: 'project',
              require: { php: '^8.2' },
              autoload: { 'psr-4': { 'App\\': 'src/' } },
              scripts: { serve: 'php -S localhost:8000 -t public' },
            },
            null,
            2,
          )}\n`,
        },
      ],
      warnings:
        application.views.length > 0 ? ['Pure PHP is an API target; views were not rendered.'] : [],
    };
  }
}
