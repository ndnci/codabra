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

const goTypeMap: Record<string, string> = {
  string: 'string',
  uuid: 'string',
  number: 'int',
  boolean: 'bool',
  date: 'time.Time',
  date_now: 'time.Time',
};

function goType(field: ApplicationField): string {
  const type = goTypeMap[field.type] ?? field.type;
  const value =
    field.relation?.cardinality === 'one-to-many' || field.relation?.cardinality === 'many-to-many'
      ? `[]${type}`
      : type;
  return field.required ? value : `*${value}`;
}

function renderModel(model: ApplicationModel): GeneratedFile {
  const usesTime = model.fields.some((field) => ['date', 'date_now'].includes(field.type));
  const fields = model.fields
    .map(
      (field) =>
        `\t${field.name.charAt(0).toUpperCase()}${field.name.slice(1)} ${goType(field)} \`json:"${field.name}${field.required ? '' : ',omitempty'}"\``,
    )
    .join('\n');
  return {
    path: `internal/domain/${camelCase(model.name)}.go`,
    content: `package domain\n\n${generatedHeader('//')}\n${usesTime ? '\nimport "time"\n' : ''}\ntype ${model.name} struct {\n\tID string \`json:"id"\`\n${fields}\n}\n`,
  };
}

function renderRepositoryPort(model: ApplicationModel): GeneratedFile {
  return {
    path: `internal/application/ports/${camelCase(model.name)}_repository.go`,
    content: `package ports\n\n${generatedHeader('//')}\nimport (\n\t"context"\n\t"codabra-app/internal/domain"\n)\n\ntype ${model.name}Repository interface {\n\tList(context.Context) ([]domain.${model.name}, error)\n\tGet(context.Context, string) (domain.${model.name}, bool, error)\n\tCreate(context.Context, domain.${model.name}) (domain.${model.name}, error)\n\tUpdate(context.Context, string, domain.${model.name}) (domain.${model.name}, bool, error)\n\tDelete(context.Context, string) (bool, error)\n}\n`,
  };
}

function renderRepositoryAdapter(model: ApplicationModel): GeneratedFile {
  const lower = camelCase(model.name);
  return {
    path: `internal/infrastructure/memory/${lower}_repository.go`,
    content: `package memory\n\n${generatedHeader('//')}\nimport (\n\t"context"\n\t"crypto/rand"\n\t"encoding/hex"\n\t"sync"\n\t"codabra-app/internal/application/ports"\n\t"codabra-app/internal/domain"\n)\n\ntype ${model.name}Repository struct {\n\tmu sync.RWMutex\n\trecords map[string]domain.${model.name}\n}\n\nvar _ ports.${model.name}Repository = (*${model.name}Repository)(nil)\n\nfunc New${model.name}Repository() *${model.name}Repository {\n\treturn &${model.name}Repository{records: make(map[string]domain.${model.name})}\n}\n\nfunc (r *${model.name}Repository) List(_ context.Context) ([]domain.${model.name}, error) {\n\tr.mu.RLock(); defer r.mu.RUnlock()\n\titems := make([]domain.${model.name}, 0, len(r.records))\n\tfor _, item := range r.records { items = append(items, item) }\n\treturn items, nil\n}\n\nfunc (r *${model.name}Repository) Get(_ context.Context, id string) (domain.${model.name}, bool, error) {\n\tr.mu.RLock(); defer r.mu.RUnlock()\n\titem, ok := r.records[id]\n\treturn item, ok, nil\n}\n\nfunc (r *${model.name}Repository) Create(_ context.Context, item domain.${model.name}) (domain.${model.name}, error) {\n\tr.mu.Lock(); defer r.mu.Unlock()\n\tbytes := make([]byte, 16); _, _ = rand.Read(bytes); item.ID = hex.EncodeToString(bytes)\n\tr.records[item.ID] = item\n\treturn item, nil\n}\n\nfunc (r *${model.name}Repository) Update(_ context.Context, id string, item domain.${model.name}) (domain.${model.name}, bool, error) {\n\tr.mu.Lock(); defer r.mu.Unlock()\n\tif _, ok := r.records[id]; !ok { return domain.${model.name}{}, false, nil }\n\titem.ID = id; r.records[id] = item\n\treturn item, true, nil\n}\n\nfunc (r *${model.name}Repository) Delete(_ context.Context, id string) (bool, error) {\n\tr.mu.Lock(); defer r.mu.Unlock()\n\tif _, ok := r.records[id]; !ok { return false, nil }\n\tdelete(r.records, id)\n\treturn true, nil\n}\n`,
  };
}

function goRoutePath(endpoint: ApplicationEndpoint): string {
  return endpoint.path.replace(/:([A-Za-z_][A-Za-z0-9_]*)/g, '{$1}');
}

function handlerName(endpoint: ApplicationEndpoint): string {
  const operation = endpoint.operation;
  return `${operation.kind}${'model' in operation ? operation.model : 'Custom'}`;
}

function renderHandler(endpoint: ApplicationEndpoint): string {
  const operation = endpoint.operation;
  if (!('model' in operation)) {
    return `func ${handlerName(endpoint)}(w http.ResponseWriter, _ *http.Request) { http.Error(w, "custom function adapter required", http.StatusNotImplemented) }`;
  }
  const model = operation.model;
  const repository = `${camelCase(model)}Repository`;
  const prelude = `func ${handlerName(endpoint)}(w http.ResponseWriter, r *http.Request) {\n\tw.Header().Set("Content-Type", "application/json")`;
  const handlers: Record<string, string> = {
    list: `items, err := ${repository}.List(r.Context())\n\tif err != nil { http.Error(w, err.Error(), 500); return }\n\t_ = json.NewEncoder(w).Encode(items)`,
    get: `item, ok, err := ${repository}.Get(r.Context(), r.PathValue("id"))\n\tif err != nil { http.Error(w, err.Error(), 500); return }; if !ok { http.NotFound(w, r); return }\n\t_ = json.NewEncoder(w).Encode(item)`,
    create: `var input domain.${model}\n\tif err := json.NewDecoder(r.Body).Decode(&input); err != nil { http.Error(w, "invalid JSON", 400); return }\n\titem, err := ${repository}.Create(r.Context(), input)\n\tif err != nil { http.Error(w, err.Error(), 500); return }; w.WriteHeader(http.StatusCreated)\n\t_ = json.NewEncoder(w).Encode(item)`,
    update: `var input domain.${model}\n\tif err := json.NewDecoder(r.Body).Decode(&input); err != nil { http.Error(w, "invalid JSON", 400); return }\n\titem, ok, err := ${repository}.Update(r.Context(), r.PathValue("id"), input)\n\tif err != nil { http.Error(w, err.Error(), 500); return }; if !ok { http.NotFound(w, r); return }\n\t_ = json.NewEncoder(w).Encode(item)`,
    delete: `ok, err := ${repository}.Delete(r.Context(), r.PathValue("id"))\n\tif err != nil { http.Error(w, err.Error(), 500); return }; if !ok { http.NotFound(w, r); return }\n\tw.WriteHeader(http.StatusNoContent)`,
  };
  return `${prelude}\n\t${handlers[operation.kind]}\n}`;
}

function renderHttp(application: ApplicationDefinition): GeneratedFile {
  const repositories = application.models
    .map((model) => `var ${camelCase(model.name)}Repository = memory.New${model.name}Repository()`)
    .join('\n');
  const routes = application.endpoints
    .map((endpoint) => {
      const handler = handlerName(endpoint);
      const wrapped = endpoint.requiresAuthentication
        ? `requireAuthentication(${handler})`
        : `http.HandlerFunc(${handler})`;
      return `\tmux.Handle("${endpoint.method} ${goRoutePath(endpoint)}", ${wrapped})`;
    })
    .join('\n');
  const handlers = application.endpoints.map(renderHandler).join('\n\n');
  return {
    path: 'internal/interfaces/httpapi/router.go',
    content: `package httpapi\n\n${generatedHeader('//')}\nimport (\n\t"encoding/json"\n\t"net/http"\n\t"strings"\n\t"codabra-app/internal/domain"\n\t"codabra-app/internal/infrastructure/memory"\n)\n\n${repositories}\n\nfunc Router() http.Handler {\n\tmux := http.NewServeMux()\n${routes}\n\treturn mux\n}\n\nfunc requireAuthentication(next http.HandlerFunc) http.HandlerFunc {\n\treturn func(w http.ResponseWriter, r *http.Request) {\n\t\tif !strings.HasPrefix(r.Header.Get("Authorization"), "Bearer ") { http.Error(w, "unauthorized", http.StatusUnauthorized); return }\n\t\tnext(w, r)\n\t}\n}\n\n${handlers}\n`,
  };
}

export class GoRenderer implements TargetRenderer {
  readonly target = 'go';

  render(application: ApplicationDefinition): RenderResult {
    return {
      files: [
        ...application.models.flatMap((model) => [
          renderModel(model),
          renderRepositoryPort(model),
          renderRepositoryAdapter(model),
        ]),
        renderHttp(application),
        {
          path: 'cmd/api/main.go',
          content: `package main\n\n${generatedHeader('//')}\nimport (\n\t"log"\n\t"net/http"\n\t"os"\n\t"codabra-app/internal/interfaces/httpapi"\n)\n\nfunc main() {\n\tport := os.Getenv("PORT")\n\tif port == "" {\n\t\tport = "8080"\n\t}\n\tlog.Printf("Codabra API listening on :%s", port)\n\tlog.Fatal(http.ListenAndServe(":"+port, httpapi.Router()))\n}\n`,
        },
        { path: 'go.mod', content: 'module codabra-app\n\ngo 1.23\n' },
      ],
      warnings:
        application.views.length > 0 ? ['Go is an API target; views were not rendered.'] : [],
    };
  }
}
