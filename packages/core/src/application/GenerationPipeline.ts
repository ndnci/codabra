import { posix } from 'node:path';
import { ApplicationCompiler } from './ApplicationCompiler';
import type { ConfigSet } from '../types';
import type { GeneratedFile, RenderOptions, TargetRenderer } from '../ports/TargetRenderer';

export interface GenerationPlan {
  files: GeneratedFile[];
  warnings: string[];
  errors: string[];
}

function validateFilePath(filePath: string): string | undefined {
  if (!filePath || filePath.startsWith('/') || filePath.includes('\\')) {
    return `Generated path must be a relative POSIX path: "${filePath}"`;
  }

  const normalized = posix.normalize(filePath);
  if (normalized === '..' || normalized.startsWith('../')) {
    return `Generated path escapes the target directory: "${filePath}"`;
  }
  if (normalized !== filePath) return `Generated path is not normalized: "${filePath}"`;
  return undefined;
}

/** Coordinates the use case while keeping filesystem I/O outside the core. */
export class GenerationPipeline {
  constructor(private readonly compiler = new ApplicationCompiler()) {}

  generate(config: ConfigSet, renderer: TargetRenderer, options?: RenderOptions): GenerationPlan {
    const compilation = this.compiler.compile(config);
    if (!compilation.application) {
      return { files: [], warnings: compilation.warnings, errors: compilation.errors };
    }

    const rendered = renderer.render(compilation.application, options);
    const errors: string[] = [];
    const seenPaths = new Set<string>();

    for (const file of rendered.files) {
      const pathError = validateFilePath(file.path);
      if (pathError) errors.push(pathError);
      if (seenPaths.has(file.path)) errors.push(`Renderer emitted duplicate path: "${file.path}"`);
      seenPaths.add(file.path);
    }

    return {
      files: errors.length === 0 ? rendered.files : [],
      warnings: [...compilation.warnings, ...rendered.warnings],
      errors,
    };
  }
}
