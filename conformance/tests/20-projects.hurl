# CRUD, defaults, validation, unique fields and policies, on projects.
POST {{base}}/api/auth/register
{"email": "owner-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 201
[Captures]
owner: jsonpath "$.token"
owner_id: jsonpath "$.account.id"

POST {{base}}/api/auth/register
{"email": "other-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 201
[Captures]
other: jsonpath "$.token"

# Defaults, the owner set from the session, optional fields as null, fields in order.
POST {{base}}/api/projects
Authorization: Bearer {{owner}}
{"name": "Apollo {{owner_id}}"}
HTTP 201
[Captures]
project: jsonpath "$.id"
name: jsonpath "$.name"
[Asserts]
jsonpath "$.owner" == {{owner_id}}
jsonpath "$.website" == null
jsonpath "$.budget" == null
jsonpath "$.archived" == false
jsonpath "$.taskCount" == 0
jsonpath "$.createdAt" matches "^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}\\.\\d{3}Z$"
body matches "^\\{\"id\":\"[^\"]+\",\"owner\":\"[^\"]+\",\"name\":\"[^\"]+\",\"website\":null,\"budget\":null,\"archived\":false,\"taskCount\":0,\"createdAt\":\"[^\"]+\",\"updatedAt\":\"[^\"]+\"\\}$"

GET {{base}}/api/projects/{{project}}
HTTP 200
[Asserts]
jsonpath "$.name" == {{name}}

# Validation: types, required fields, rules, read-only and unknown fields, all at once.
POST {{base}}/api/projects
Authorization: Bearer {{owner}}
{"name": "   ", "website": "ftp://example.com", "budget": -1, "archived": "no", "taskCount": 3, "owner": "{{owner_id}}"}
HTTP 422
[Asserts]
jsonpath "$.error.fields.name" count == 1
jsonpath "$.error.fields.name[0]" == "must not be blank"
jsonpath "$.error.fields.website" count == 1
jsonpath "$.error.fields.website[0]" == "must be a valid URL"
jsonpath "$.error.fields.budget" count == 1
jsonpath "$.error.fields.budget[0]" == "must be at least 0"
jsonpath "$.error.fields.archived" count == 1
jsonpath "$.error.fields.archived[0]" == "must be a boolean"
jsonpath "$.error.fields.taskCount" count == 1
jsonpath "$.error.fields.taskCount[0]" == "is not allowed"
jsonpath "$.error.fields.owner" count == 1
jsonpath "$.error.fields.owner[0]" == "is not allowed"

POST {{base}}/api/projects
Authorization: Bearer {{owner}}
{"name": null, "archived": null, "budget": "12"}
HTTP 422
[Asserts]
jsonpath "$.error.fields.name" count == 1
jsonpath "$.error.fields.name[0]" == "is required"
jsonpath "$.error.fields.archived" count == 1
jsonpath "$.error.fields.archived[0]" == "is required"
jsonpath "$.error.fields.budget" count == 1
jsonpath "$.error.fields.budget[0]" == "must be a number"

POST {{base}}/api/projects
Authorization: Bearer {{owner}}
{"name": "A name that is much, much longer than the sixty characters it may have"}
HTTP 422
[Asserts]
jsonpath "$.error.fields.name" count == 1
jsonpath "$.error.fields.name[0]" == "must be at most 60 characters long"

POST {{base}}/api/projects
Authorization: Bearer {{other}}
{"name": "{{name}}"}
HTTP 409
[Asserts]
jsonpath "$.error.fields.name" count == 1
jsonpath "$.error.fields.name[0]" == "is already taken"

# Partial update: missing fields are unchanged, null clears an optional field.
PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
{"website": "https://example.com/apollo", "budget": 1250.5}
HTTP 200
[Asserts]
jsonpath "$.name" == {{name}}
jsonpath "$.website" == "https://example.com/apollo"
jsonpath "$.budget" == 1250.5

PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
{"website": null, "budget": 3}
HTTP 200
[Asserts]
jsonpath "$.website" == null
jsonpath "$.budget" == 3

PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
{"name": null}
HTTP 422
[Asserts]
jsonpath "$.error.fields.name" count == 1
jsonpath "$.error.fields.name[0]" == "is required"

# Updating to the record's own unique value is not a conflict.
PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
{"name": "{{name}}"}
HTTP 200

# Policies: only the owner updates and deletes.
PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{other}}
{"name": "Taken over"}
HTTP 403
[Asserts]
jsonpath "$.error.code" == "forbidden"
jsonpath "$.error.message" == "You are not allowed to do this."

# A missing record is reported before the policy.
PATCH {{base}}/api/projects/{{newUuid}}
Authorization: Bearer {{other}}
{"name": "Nothing"}
HTTP 404

DELETE {{base}}/api/projects/{{project}}
Authorization: Bearer {{other}}
HTTP 403

# An archived project is visible to its owner only, in lists too.
PATCH {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
{"archived": true}
HTTP 200

GET {{base}}/api/projects/{{project}}
HTTP 403

GET {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
HTTP 200

GET {{base}}/api/projects?archived=true
Authorization: Bearer {{owner}}
HTTP 200
[Asserts]
jsonpath "$[?(@.id == '{{project}}')].archived" == true
jsonpath "$[?(@.archived == false)]" not exists

GET {{base}}/api/projects?archived=true
HTTP 200
[Asserts]
jsonpath "$[?(@.id == '{{project}}')]" not exists

GET {{base}}/api/projects?archived=maybe
HTTP 422
[Asserts]
jsonpath "$.error.fields.archived" count == 1
jsonpath "$.error.fields.archived[0]" == "must be a boolean"

DELETE {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
HTTP 204
[Asserts]
bytes count == 0

GET {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
HTTP 404

DELETE {{base}}/api/projects/{{project}}
Authorization: Bearer {{owner}}
HTTP 404
