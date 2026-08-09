import type { ApplicationDefinition } from '../domain/application';

export interface GeneratedFile {
  /** POSIX path relative to the target application directory. */
  path: string;
  content: string;
}

export interface RenderOptions {
  database?: string;
  orm?: string;
  features?: string[];
}

export interface RenderResult {
  files: GeneratedFile[];
  warnings: string[];
}

/** Output port implemented once per framework target. */
export interface TargetRenderer {
  readonly target: string;
  render(application: ApplicationDefinition, options?: RenderOptions): RenderResult;
}
