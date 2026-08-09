import type { ConfigSet, ModelDefinition, RouteDefinition } from '../types';
import { normaliseField } from '../validator/ModelValidator';
import { validateModels } from '../validator/ModelValidator';
import { validateRoutes } from '../validator/RouteValidator';
import {
  normalizeParameters,
  type ApplicationDefinition,
  type ApplicationEndpoint,
  type ApplicationModel,
  type EndpointOperation,
} from '../domain/application';
import { expandBuiltInFeatures } from '../features/BuiltInFeatures';

export interface ApplicationCompilation {
  application?: ApplicationDefinition;
  errors: string[];
  warnings: string[];
}

function formatValidationErrors(config: ConfigSet): string[] {
  const modelErrors = validateModels(config.models).map(
    (error) => `[model:${error.model}${error.field ? `.${error.field}` : ''}] ${error.message}`,
  );
  const routeErrors = validateRoutes(config.routes).map(
    (error) => `[route:${error.route}] ${error.message}`,
  );
  return [...modelErrors, ...routeErrors];
}

function compileModel(model: ModelDefinition): ApplicationModel {
  return {
    name: model.name,
    fields: Object.entries(model.fields).map(([name, raw]) => {
      const field = normaliseField(raw);
      return {
        name,
        type: field.type,
        required: field.required ?? true,
        unique: field.unique ?? false,
        ...(field.default === undefined ? {} : { defaultValue: field.default }),
        ...(field.relation
          ? {
              relation: {
                model: field.relation.model,
                cardinality: field.relation.type,
              },
            }
          : {}),
      };
    }),
  };
}

function responseModel(route: RouteDefinition, models: ApplicationModel[]): string | undefined {
  const explicit = route.response?.replace(/\[\]$/, '').trim();
  if (explicit && models.some((model) => model.name === explicit)) return explicit;

  const resourceSegment = route.path
    .split('/')
    .filter((segment) => segment && !segment.startsWith(':'))
    .at(-1);
  if (!resourceSegment) return undefined;

  const normalizedResource = resourceSegment.toLowerCase();
  return models.find((model) => {
    const name = model.name.toLowerCase();
    return (
      normalizedResource === name ||
      normalizedResource === `${name}s` ||
      normalizedResource === `${name}es`
    );
  })?.name;
}

function endpointOperation(route: RouteDefinition, models: ApplicationModel[]): EndpointOperation {
  if (route.redirect) return { kind: 'redirect', destination: route.redirect };
  if (route.function) return { kind: 'custom', functionName: route.function };

  const model = responseModel(route, models);
  if (!model) return { kind: 'custom' };

  const targetsOne = route.path.split('/').some((segment) => segment.startsWith(':'));
  switch (route.method) {
    case 'GET':
      return { kind: targetsOne ? 'get' : 'list', model };
    case 'POST':
      return { kind: 'create', model };
    case 'PUT':
    case 'PATCH':
      return { kind: 'update', model };
    case 'DELETE':
      return { kind: 'delete', model };
  }
}

function compileEndpoint(route: RouteDefinition, models: ApplicationModel[]): ApplicationEndpoint {
  return {
    method: route.method,
    path: route.path,
    parameters: normalizeParameters(route.params),
    body: normalizeParameters(route.body),
    operation: endpointOperation(route, models),
    response: route.response,
    requiresAuthentication: route.auth ?? false,
    voter: route.voter,
  };
}

/** Application service that translates configuration into the canonical domain model. */
export class ApplicationCompiler {
  compile(config: ConfigSet): ApplicationCompilation {
    const expanded = expandBuiltInFeatures(config);
    const errors = formatValidationErrors(expanded);
    if (errors.length > 0) return { errors, warnings: [] };

    const models = expanded.models.map(compileModel);
    return {
      application: {
        features: expanded.features ?? [],
        models,
        endpoints: expanded.routes.map((route) => compileEndpoint(route, models)),
        views: expanded.views,
        functions: expanded.functions,
        events: expanded.events,
        voters: expanded.voters,
      },
      errors: [],
      warnings: [],
    };
  }
}
