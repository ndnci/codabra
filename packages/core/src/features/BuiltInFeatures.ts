import type {
  BuiltInFeatureName,
  ConfigSet,
  FieldShorthand,
  ModelDefinition,
  RouteDefinition,
} from '../types';

interface FeatureDefinition {
  dependencies?: BuiltInFeatureName[];
  models: ModelDefinition[];
  routes: RouteDefinition[];
}

const features: Record<BuiltInFeatureName, FeatureDefinition> = {
  auth: {
    models: [
      {
        name: 'Account',
        fields: {
          email: { type: 'string', unique: true },
          passwordHash: 'string',
          roles: 'string',
          createdAt: 'date_now',
        },
      },
    ],
    routes: [
      {
        method: 'POST',
        path: '/api/auth/register',
        body: {
          email: { type: 'string', required: true, validation: ['notEmpty', 'isEmail'] },
          passwordHash: { type: 'string', required: true, validation: ['notEmpty'] },
        },
        response: 'Account',
      },
      {
        method: 'GET',
        path: '/api/account/:id',
        params: { id: 'uuid' },
        response: 'Account',
        auth: true,
      },
    ],
  },
  admin: {
    dependencies: ['auth'],
    models: [],
    routes: [
      {
        method: 'GET',
        path: '/api/admin/accounts',
        response: 'Account[]',
        auth: true,
      },
    ],
  },
  comments: {
    models: [
      {
        name: 'Comment',
        fields: {
          resourceType: 'string',
          resourceId: 'uuid',
          authorId: 'uuid',
          body: 'string',
          createdAt: 'date_now',
        },
      },
    ],
    routes: [
      { method: 'GET', path: '/api/comments', response: 'Comment[]' },
      {
        method: 'POST',
        path: '/api/comments',
        body: {
          resourceType: { type: 'string', required: true, validation: ['notEmpty'] },
          resourceId: { type: 'uuid', required: true, validation: ['isUUID'] },
          authorId: { type: 'uuid', required: true, validation: ['isUUID'] },
          body: { type: 'string', required: true, validation: ['notEmpty'] },
        },
        response: 'Comment',
        auth: true,
      },
      {
        method: 'GET',
        path: '/api/comments/:id',
        params: { id: 'uuid' },
        response: 'Comment',
      },
      {
        method: 'DELETE',
        path: '/api/comments/:id',
        params: { id: 'uuid' },
        auth: true,
      },
    ],
  },
};

function cloneField(field: FieldShorthand): FieldShorthand {
  return typeof field === 'string'
    ? field
    : { ...field, ...(field.relation ? { relation: { ...field.relation } } : {}) };
}

function mergeModel(target: ModelDefinition[], source: ModelDefinition): void {
  const current = target.find((model) => model.name === source.name);
  if (!current) {
    target.push({
      name: source.name,
      fields: Object.fromEntries(
        Object.entries(source.fields).map(([name, field]) => [name, cloneField(field)]),
      ),
    });
    return;
  }

  for (const [name, field] of Object.entries(source.fields)) {
    if (!(name in current.fields)) current.fields[name] = cloneField(field);
  }
}

function addRoute(target: RouteDefinition[], route: RouteDefinition): void {
  if (!target.some((current) => current.method === route.method && current.path === route.path)) {
    target.push(structuredClone(route));
  }
}

function resolveFeatures(selected: BuiltInFeatureName[]): BuiltInFeatureName[] {
  const resolved = new Set<BuiltInFeatureName>();
  const visit = (name: BuiltInFeatureName): void => {
    for (const dependency of features[name].dependencies ?? []) visit(dependency);
    resolved.add(name);
  };
  selected.forEach(visit);
  return [...resolved];
}

/** Expands reusable kits without overwriting explicit user fields or routes. */
export function expandBuiltInFeatures(config: ConfigSet): ConfigSet {
  const selected = resolveFeatures(config.features ?? []);
  const expanded: ConfigSet = {
    ...config,
    models: config.models.map((model) => ({
      ...model,
      fields: Object.fromEntries(
        Object.entries(model.fields).map(([name, field]) => [name, cloneField(field)]),
      ),
    })),
    routes: config.routes.map((route) => structuredClone(route)),
    features: selected,
  };

  for (const name of selected) {
    const feature = features[name];
    feature.models.forEach((model) => mergeModel(expanded.models, model));
    feature.routes.forEach((route) => addRoute(expanded.routes, route));
  }
  return expanded;
}
