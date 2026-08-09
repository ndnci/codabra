import {
  generateAuthFile,
  generateFunctionFile,
  generateModelInterface,
  generateNextPage,
  generateNextRouteFile,
  generateVoterFile,
  getOrmAdapter,
  groupRoutesByPath,
  type ApplicationDefinition,
  type ApplicationModel,
  type FieldShorthand,
  type GeneratedFile,
  type ModelDefinition,
  type ParamShorthand,
  type RenderOptions,
  type RenderResult,
  type RouteDefinition,
  type TargetRenderer,
} from '@codabra/core';

function toConfigModel(model: ApplicationModel): ModelDefinition {
  const fields = Object.fromEntries(
    model.fields.map((field) => {
      const definition: FieldShorthand = {
        type: field.type,
        required: field.required,
        unique: field.unique,
        ...(field.defaultValue === undefined ? {} : { default: field.defaultValue }),
        ...(field.relation
          ? {
              relation: {
                model: field.relation.model,
                type: field.relation.cardinality,
              },
            }
          : {}),
      };
      return [field.name, definition];
    }),
  );
  return { name: model.name, fields };
}

function toParams(
  parameters: ApplicationDefinition['endpoints'][number]['parameters'],
): Record<string, ParamShorthand> | undefined {
  if (parameters.length === 0) return undefined;
  return Object.fromEntries(
    parameters.map((parameter) => [
      parameter.name,
      {
        type: parameter.type,
        required: parameter.required,
        validation: parameter.validation,
      },
    ]),
  );
}

function toConfigRoute(endpoint: ApplicationDefinition['endpoints'][number]): RouteDefinition {
  const operation = endpoint.operation;
  const inferredResponse =
    'model' in operation ? `${operation.model}${operation.kind === 'list' ? '[]' : ''}` : undefined;
  return {
    method: endpoint.method,
    path: endpoint.path,
    params: toParams(endpoint.parameters),
    body: toParams(endpoint.body),
    response: endpoint.response ?? inferredResponse,
    auth: endpoint.requiresAuthentication,
    voter: endpoint.voter,
    function: operation.kind === 'custom' ? operation.functionName : undefined,
    redirect: operation.kind === 'redirect' ? operation.destination : undefined,
  };
}

function withoutUnusedDrizzleImport(content: string): string {
  return content.includes('eq(')
    ? content
    : content.replace("import { eq } from 'drizzle-orm';\n", '');
}

export class NextjsRenderer implements TargetRenderer {
  readonly target = 'nextjs';

  render(application: ApplicationDefinition, options?: RenderOptions): RenderResult {
    const orm = getOrmAdapter(options?.orm ?? 'drizzle', options?.database ?? 'sqlite');
    const models = application.models.map(toConfigModel);
    const routes = application.endpoints.map(toConfigRoute);
    const files: GeneratedFile[] = [];

    for (const model of models) {
      files.push({
        path: `src/types/${model.name}.ts`,
        content: generateModelInterface(model),
      });
    }

    if (models.length > 0) {
      files.push(
        { path: orm.getSchemaFilePath(), content: orm.generateSchemaFile(models) },
        { path: orm.getClientFilePath(), content: orm.generateClientFile() },
      );
    }

    for (const fn of application.functions) {
      files.push({
        path: `src/lib/functions/${fn.name}.ts`,
        content: generateFunctionFile(fn, orm),
      });
    }
    for (const voter of application.voters) {
      files.push({
        path: `src/lib/voters/${voter.name}.ts`,
        content: generateVoterFile(voter),
      });
    }
    if (routes.some((route) => route.auth || route.voter) || application.voters.length > 0) {
      files.push({ path: 'src/lib/auth.ts', content: generateAuthFile() });
    }

    const context = {
      models,
      functions: application.functions,
      events: application.events,
      voters: application.voters,
      orm,
    };
    for (const [segment, groupedRoutes] of groupRoutesByPath(routes)) {
      files.push({
        path: `src/app/${segment}/route.ts`,
        content: withoutUnusedDrizzleImport(generateNextRouteFile(groupedRoutes, context)),
      });
    }

    for (const view of application.views) {
      const viewPath = (view.path ?? `/${view.name.toLowerCase()}`).replace(/^\//, '');
      files.push({ path: `src/app/${viewPath}/page.tsx`, content: generateNextPage(view) });
    }

    return { files, warnings: [] };
  }
}
