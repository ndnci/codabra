# Relations, every scalar type, enums, patterns, list filters and events, on tasks.
POST {{base}}/api/auth/register
{"email": "tasks-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 201
[Captures]
token: jsonpath "$.token"
account: jsonpath "$.account.id"

POST {{base}}/api/projects
Authorization: Bearer {{token}}
{"name": "Tasks {{account}}"}
HTTP 201
[Captures]
project: jsonpath "$.id"

POST {{base}}/api/tasks
{"project": "{{project}}", "title": "Write the plan", "estimate": 5.0, "dueOn": "2026-03-01", "startsAt": "2026-02-27T09:30:00+01:00", "code": "PLN-1", "contact": "lead@example.com", "notes": "First"}
HTTP 201
[Captures]
task: jsonpath "$.id"
[Asserts]
jsonpath "$.priority" == "normal"
jsonpath "$.estimate" == 5
jsonpath "$.dueOn" == "2026-03-01"
jsonpath "$.startsAt" == "2026-02-27T08:30:00.000Z"
jsonpath "$.doneAt" == null
jsonpath "$.notes" == "First"

POST {{base}}/api/tasks
{"project": "{{project}}", "title": "Review", "priority": "high"}
HTTP 201
[Captures]
review: jsonpath "$.id"
[Asserts]
jsonpath "$.estimate" == null
jsonpath "$.code" == null

# The created event counted both tasks.
GET {{base}}/api/projects/{{project}}
HTTP 200
[Asserts]
jsonpath "$.taskCount" == 2

POST {{base}}/api/tasks
{"project": "{{newUuid}}", "title": "No", "priority": "urgent", "estimate": 2.5, "dueOn": "2026-02-30", "startsAt": "tomorrow", "code": "pln-1", "contact": "nobody"}
HTTP 422
[Asserts]
jsonpath "$.error.fields.project" count == 1
jsonpath "$.error.fields.project[0]" == "must be the id of an existing record"
jsonpath "$.error.fields.title" count == 1
jsonpath "$.error.fields.title[0]" == "must be at least 3 characters long"
jsonpath "$.error.fields.priority" count == 1
jsonpath "$.error.fields.priority[0]" == "must be one of the allowed values"
jsonpath "$.error.fields.estimate" count == 1
jsonpath "$.error.fields.estimate[0]" == "must be an integer"
jsonpath "$.error.fields.dueOn" count == 1
jsonpath "$.error.fields.dueOn[0]" == "must be a date (YYYY-MM-DD)"
jsonpath "$.error.fields.startsAt" count == 1
jsonpath "$.error.fields.startsAt[0]" == "must be a date and time (RFC 3339)"
jsonpath "$.error.fields.code" count == 1
jsonpath "$.error.fields.code[0]" == "Use three capitals, a dash and a number"
jsonpath "$.error.fields.contact" count == 1
jsonpath "$.error.fields.contact[0]" == "must be a valid email address"

POST {{base}}/api/tasks
{"project": "not-a-uuid", "title": "Valid title", "estimate": 101}
HTTP 422
[Asserts]
jsonpath "$.error.fields.project" count == 1
jsonpath "$.error.fields.project[0]" == "must be the id of an existing record"
jsonpath "$.error.fields.estimate" count == 1
jsonpath "$.error.fields.estimate[0]" == "must be at most 100"

POST {{base}}/api/tasks
{"project": "{{project}}", "title": "Duplicate code", "code": "PLN-1"}
HTTP 409
[Asserts]
jsonpath "$.error.fields.code" count == 1
jsonpath "$.error.fields.code[0]" == "is already taken"

GET {{base}}/api/tasks?project={{project}}
HTTP 200
[Asserts]
jsonpath "$" count == 2
jsonpath "$[0].id" == {{task}}
jsonpath "$[1].id" == {{review}}

GET {{base}}/api/tasks?project={{project}}&priority=high
HTTP 200
[Asserts]
jsonpath "$" count == 1
jsonpath "$[0].id" == {{review}}

GET {{base}}/api/tasks?priority=urgent&project=nope
HTTP 422
[Asserts]
jsonpath "$.error.fields.priority" count == 1
jsonpath "$.error.fields.priority[0]" == "must be one of the allowed values"
jsonpath "$.error.fields.project" count == 1
jsonpath "$.error.fields.project[0]" == "must be a UUID"

PATCH {{base}}/api/tasks/{{task}}
{"estimate": null, "startsAt": null, "priority": "low"}
HTTP 200
[Asserts]
jsonpath "$.estimate" == null
jsonpath "$.startsAt" == null
jsonpath "$.priority" == "low"
jsonpath "$.title" == "Write the plan"

# Deleting a project deletes its tasks.
DELETE {{base}}/api/projects/{{project}}
Authorization: Bearer {{token}}
HTTP 204

GET {{base}}/api/tasks/{{task}}
HTTP 404
