import { describe, expect, it } from 'vitest';
import type { ConfigSet } from '../types';
import { ApplicationCompiler } from './ApplicationCompiler';
import { GenerationPipeline } from './GenerationPipeline';
import type { TargetRenderer } from '../ports/TargetRenderer';

const config: ConfigSet = {
  models: [
    {
      name: 'User',
      fields: {
        email: { type: 'string', unique: true },
        enabled: { type: 'boolean', default: true },
      },
    },
  ],
  routes: [
    { method: 'GET', path: '/api/users', response: 'User[]' },
    { method: 'DELETE', path: '/api/users/:id', params: { id: 'uuid' } },
  ],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('ApplicationCompiler', () => {
  it('creates a framework-independent application definition', () => {
    const result = new ApplicationCompiler().compile(config);

    expect(result.errors).toEqual([]);
    expect(result.application?.models[0]).toMatchObject({
      name: 'User',
      fields: [
        { name: 'email', type: 'string', required: true, unique: true },
        { name: 'enabled', type: 'boolean', defaultValue: true },
      ],
    });
    expect(result.application?.endpoints.map((endpoint) => endpoint.operation)).toEqual([
      { kind: 'list', model: 'User' },
      { kind: 'delete', model: 'User' },
    ]);
    expect(JSON.stringify(result.application)).not.toMatch(/next|typescript|php|symfony|express/i);
  });
});

describe('GenerationPipeline', () => {
  it('passes the canonical model to a target renderer', () => {
    const renderer: TargetRenderer = {
      target: 'test',
      render: (application) => ({
        files: [{ path: 'src/models.txt', content: application.models[0]?.name ?? '' }],
        warnings: [],
      }),
    };

    expect(new GenerationPipeline().generate(config, renderer)).toEqual({
      files: [{ path: 'src/models.txt', content: 'User' }],
      warnings: [],
      errors: [],
    });
  });

  it('rejects duplicate and escaping output paths', () => {
    const renderer: TargetRenderer = {
      target: 'unsafe',
      render: () => ({
        files: [
          { path: '../secret', content: '' },
          { path: 'same.txt', content: 'one' },
          { path: 'same.txt', content: 'two' },
        ],
        warnings: [],
      }),
    };

    const result = new GenerationPipeline().generate(config, renderer);
    expect(result.files).toEqual([]);
    expect(result.errors).toHaveLength(2);
  });
});
