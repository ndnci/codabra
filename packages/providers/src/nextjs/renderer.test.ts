import { describe, expect, it } from 'vitest';
import { ApplicationCompiler, type ConfigSet } from '@codabra/core';
import { NextjsRenderer } from './renderer';

const config: ConfigSet = {
  models: [{ name: 'User', fields: { email: 'string' } }],
  routes: [{ method: 'DELETE', path: '/api/users/:id', auth: true }],
  views: [],
  functions: [],
  events: [],
  voters: [],
};

describe('NextjsRenderer', () => {
  it('uses the canonical operation and the Next 16 asynchronous route context', () => {
    const application = new ApplicationCompiler().compile(config).application!;
    const result = new NextjsRenderer().render(application, {
      orm: 'drizzle',
      database: 'sqlite',
    });
    const route = result.files.find((file) => file.path === 'src/app/api/users/[id]/route.ts');

    expect(route?.content).toContain('params: Promise<{ id: string }>');
    expect(route?.content).toContain('const { id } = await params;');
    expect(route?.content).toContain('.delete(users)');
    expect(route?.content).toContain('.where(eq(users.id, id))');
  });
});
