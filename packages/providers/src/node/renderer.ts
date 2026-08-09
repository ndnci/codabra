import type {
  ApplicationDefinition,
  ApplicationEndpoint,
  ApplicationField,
  ApplicationModel,
  GeneratedFile,
  RenderResult,
  TargetRenderer,
} from '@codabra/core';
import { camelCase, generatedHeader } from '../shared/generate';

const typeMap: Record<string, string> = {
  string: 'string',
  uuid: 'string',
  number: 'number',
  boolean: 'boolean',
  date: 'Date',
  date_now: 'Date',
};

function fieldType(field: ApplicationField): string {
  const base = typeMap[field.type] ?? field.type;
  return field.relation?.cardinality === 'one-to-many' ||
    field.relation?.cardinality === 'many-to-many'
    ? `${base}[]`
    : base;
}

function renderModel(model: ApplicationModel): GeneratedFile {
  const fields = model.fields
    .map((field) => `  ${field.name}${field.required ? '' : '?'}: ${fieldType(field)};`)
    .join('\n');
  return {
    path: `src/domain/${model.name}.ts`,
    content: `${generatedHeader()}\n\nexport interface ${model.name} {\n  id: string;\n${fields}\n}\n`,
  };
}

function renderRepositoryPort(model: ApplicationModel): GeneratedFile {
  return {
    path: `src/application/ports/${model.name}Repository.ts`,
    content: `${generatedHeader()}\nimport type { ${model.name} } from '../../domain/${model.name}.js';\n\nexport interface ${model.name}Repository {\n  list(): Promise<${model.name}[]>;\n  get(id: string): Promise<${model.name} | undefined>;\n  create(input: Omit<${model.name}, 'id'>): Promise<${model.name}>;\n  update(id: string, input: Partial<Omit<${model.name}, 'id'>>): Promise<${model.name} | undefined>;\n  delete(id: string): Promise<boolean>;\n}\n`,
  };
}

function renderRepositoryAdapter(model: ApplicationModel): GeneratedFile {
  return {
    path: `src/infrastructure/persistence/InMemory${model.name}Repository.ts`,
    content: `${generatedHeader()}\nimport { randomUUID } from 'node:crypto';\nimport type { ${model.name}Repository } from '../../application/ports/${model.name}Repository.js';\nimport type { ${model.name} } from '../../domain/${model.name}.js';\n\nexport class InMemory${model.name}Repository implements ${model.name}Repository {\n  private readonly records = new Map<string, ${model.name}>();\n\n  async list(): Promise<${model.name}[]> {\n    return [...this.records.values()];\n  }\n\n  async get(id: string): Promise<${model.name} | undefined> {\n    return this.records.get(id);\n  }\n\n  async create(input: Omit<${model.name}, 'id'>): Promise<${model.name}> {\n    const record = { ...input, id: randomUUID() } as ${model.name};\n    this.records.set(record.id, record);\n    return record;\n  }\n\n  async update(id: string, input: Partial<Omit<${model.name}, 'id'>>): Promise<${model.name} | undefined> {\n    const current = this.records.get(id);\n    if (!current) return undefined;\n    const record = { ...current, ...input };\n    this.records.set(id, record);\n    return record;\n  }\n\n  async delete(id: string): Promise<boolean> {\n    return this.records.delete(id);\n  }\n}\n`,
  };
}

function expressPath(path: string): string {
  return path.replace(/^\/api(?=\/|$)/, '') || '/';
}

function endpointHandler(endpoint: ApplicationEndpoint): string {
  const operation = endpoint.operation;
  const model = 'model' in operation ? operation.model : undefined;
  const repository = model ? `${camelCase(model)}Repository` : undefined;
  const auth = endpoint.requiresAuthentication ? 'requireAuthentication, ' : '';
  const prefix = `router.${endpoint.method.toLowerCase()}('${expressPath(endpoint.path)}', ${auth}async (request, response) => {`;

  if (!repository) {
    if (operation.kind === 'redirect') {
      return `${prefix}\n  response.redirect('${operation.destination}');\n});`;
    }
    return `${prefix}\n  response.status(501).json({ error: 'Custom function adapter required' });\n});`;
  }

  const bodies: Record<string, string> = {
    list: `response.json(await ${repository}.list());`,
    get: `const record = await ${repository}.get(request.params.id);\n  response.status(record ? 200 : 404).json(record ?? { error: 'Not found' });`,
    create: `const record = await ${repository}.create(request.body);\n  response.status(201).json(record);`,
    update: `const record = await ${repository}.update(request.params.id, request.body);\n  response.status(record ? 200 : 404).json(record ?? { error: 'Not found' });`,
    delete: `const deleted = await ${repository}.delete(request.params.id);\n  response.status(deleted ? 204 : 404).end();`,
  };
  return `${prefix}\n  ${bodies[operation.kind]}\n});`;
}

function renderRouter(application: ApplicationDefinition): GeneratedFile {
  const imports = application.models
    .map(
      (model) =>
        `import { InMemory${model.name}Repository } from '../../infrastructure/persistence/InMemory${model.name}Repository.js';`,
    )
    .join('\n');
  const repositories = application.models
    .map(
      (model) =>
        `const ${camelCase(model.name)}Repository = new InMemory${model.name}Repository();`,
    )
    .join('\n');
  const handlers = application.endpoints.map(endpointHandler).join('\n\n');
  return {
    path: 'src/interfaces/http/router.ts',
    content: `${generatedHeader()}\nimport { Router, type RequestHandler } from 'express';\n${imports}\n\nexport const router = Router();\n${repositories}\n\nconst requireAuthentication: RequestHandler = (request, response, next) => {\n  if (!request.headers.authorization?.startsWith('Bearer ')) {\n    response.status(401).json({ error: 'Unauthorized' });\n    return;\n  }\n  next();\n};\n\n${handlers}\n`,
  };
}

function renderBootstrap(): GeneratedFile {
  return {
    path: 'src/index.ts',
    content: `${generatedHeader()}\nimport express from 'express';\nimport { router } from './interfaces/http/router.js';\n\nconst app = express();\napp.use(express.json());\napp.use('/api', router);\n\nconst port = Number(process.env.PORT ?? 3000);\napp.listen(port, () => console.log(\`Codabra API listening on :\${port}\`));\n`,
  };
}

function renderPackage(): GeneratedFile {
  return {
    path: 'package.json',
    content: `${JSON.stringify(
      {
        name: 'codabra-node-app',
        private: true,
        type: 'module',
        scripts: { dev: 'tsx watch src/index.ts', build: 'tsc', start: 'node dist/index.js' },
        dependencies: { express: '^5.1.0' },
        devDependencies: {
          '@types/express': '^5.0.0',
          '@types/node': '^22.0.0',
          tsx: '^4.19.0',
          typescript: '^5.7.0',
        },
      },
      null,
      2,
    )}\n`,
  };
}

export class NodeExpressRenderer implements TargetRenderer {
  readonly target = 'node';

  render(application: ApplicationDefinition): RenderResult {
    return {
      files: [
        ...application.models.flatMap((model) => [
          renderModel(model),
          renderRepositoryPort(model),
          renderRepositoryAdapter(model),
        ]),
        renderRouter(application),
        renderBootstrap(),
        renderPackage(),
        {
          path: 'tsconfig.json',
          content: `${JSON.stringify(
            {
              compilerOptions: {
                target: 'ES2022',
                module: 'NodeNext',
                moduleResolution: 'NodeNext',
                rootDir: 'src',
                outDir: 'dist',
                strict: true,
                esModuleInterop: true,
              },
              include: ['src'],
            },
            null,
            2,
          )}\n`,
        },
      ],
      warnings:
        application.views.length > 0
          ? ['Node/Express is an API target; declarative views were not rendered.']
          : [],
    };
  }
}
