# Functions run from endpoints: failures, transactions, expressions.
POST {{base}}/api/auth/register
{"email": "functions-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 201
[Captures]
token: jsonpath "$.token"
account: jsonpath "$.account.id"

POST {{base}}/api/projects
Authorization: Bearer {{token}}
{"name": "Functions {{account}}"}
HTTP 201
[Captures]
project: jsonpath "$.id"

POST {{base}}/api/tasks
{"project": "{{project}}", "title": "Finish"}
HTTP 201
[Captures]
task: jsonpath "$.id"

POST {{base}}/api/tasks/{{task}}/complete
HTTP 200
[Asserts]
jsonpath "$.id" == {{task}}
jsonpath "$.doneAt" matches "^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}\\.\\d{3}Z$"

POST {{base}}/api/tasks/{{task}}/complete
HTTP 409
[Asserts]
jsonpath "$.error.code" == "already_done"
jsonpath "$.error.message" == "The task is already done"

POST {{base}}/api/tasks/{{newUuid}}/complete
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"
jsonpath "$.error.message" == "Task not found"

POST {{base}}/api/tasks/{{task}}/complete
{"extra": true}
HTTP 422
[Asserts]
jsonpath "$.error.fields.extra" count == 1
jsonpath "$.error.fields.extra[0]" == "is not allowed"

GET {{base}}/api/projects/{{project}}/task-count
HTTP 200
[Asserts]
jsonpath "$" == 1

# Score: (a + b) * 2 - b / 2, integer division truncating toward zero.
GET {{base}}/api/score?a=3&b=5
HTTP 200
[Asserts]
jsonpath "$" == 14

GET {{base}}/api/score?a=-3&b=-5&label=abc
HTTP 200
[Asserts]
jsonpath "$" == 2

GET {{base}}/api/score?a=-3&b=-5
HTTP 200
[Asserts]
jsonpath "$" == -1

GET {{base}}/api/score?a=1&b=1&label=X-ray%20
HTTP 200
[Asserts]
jsonpath "$" == 9

GET {{base}}/api/score?a=8&b=2
HTTP 200
[Asserts]
jsonpath "$" == 190

GET {{base}}/api/score?a=1
HTTP 422
[Asserts]
jsonpath "$.error.fields.b" count == 1
jsonpath "$.error.fields.b[0]" == "is required"

GET {{base}}/api/score?a=1.5&b=x
HTTP 422
[Asserts]
jsonpath "$.error.fields.a" count == 1
jsonpath "$.error.fields.a[0]" == "must be an integer"
jsonpath "$.error.fields.b" count == 1
jsonpath "$.error.fields.b[0]" == "must be an integer"
