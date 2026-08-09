import type {
  EventDefinition,
  FunctionDefinition,
  HttpMethod,
  ParamShorthand,
  ValidationRule,
  ViewDefinition,
  VoterDefinition,
} from '../types';

export interface ApplicationField {
  name: string;
  type: string;
  required: boolean;
  unique: boolean;
  defaultValue?: string | number | boolean;
  relation?: {
    model: string;
    cardinality: 'one-to-one' | 'one-to-many' | 'many-to-many';
  };
}

export interface ApplicationModel {
  name: string;
  fields: ApplicationField[];
}

export interface EndpointParameter {
  name: string;
  type: string;
  required: boolean;
  validation: Array<string | ValidationRule>;
}

export type EndpointOperation =
  | { kind: 'list'; model: string }
  | { kind: 'get'; model: string }
  | { kind: 'create'; model: string }
  | { kind: 'update'; model: string }
  | { kind: 'delete'; model: string }
  | { kind: 'custom'; functionName?: string }
  | { kind: 'redirect'; destination: string };

export interface ApplicationEndpoint {
  method: HttpMethod;
  path: string;
  parameters: EndpointParameter[];
  body: EndpointParameter[];
  operation: EndpointOperation;
  response?: string;
  requiresAuthentication: boolean;
  voter?: string;
}

/**
 * Framework- and language-independent representation of an application.
 * Renderers consume this contract; configuration syntax never leaks into them.
 */
export interface ApplicationDefinition {
  features: string[];
  models: ApplicationModel[];
  endpoints: ApplicationEndpoint[];
  views: ViewDefinition[];
  functions: FunctionDefinition[];
  events: EventDefinition[];
  voters: VoterDefinition[];
}

export function normalizeParameters(
  parameters: Record<string, ParamShorthand> | undefined,
): EndpointParameter[] {
  return Object.entries(parameters ?? {}).map(([name, raw]) => {
    const parameter = typeof raw === 'string' ? { type: raw } : raw;
    return {
      name,
      type: parameter.type,
      required: parameter.required ?? false,
      validation: parameter.validation ?? [],
    };
  });
}
