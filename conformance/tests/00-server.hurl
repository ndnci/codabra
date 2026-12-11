# The server is up (retried while it starts), and unknown routes answer the shared 404.
GET {{base}}/no/such/route
[Options]
retry: 60
retry-interval: 500
HTTP 404
[Asserts]
header "Content-Type" == "application/json; charset=utf-8"
jsonpath "$.error.code" == "not_found"
jsonpath "$.error.message" == "Not found."
jsonpath "$.error.fields" not exists

# Paths match exactly: no trailing slash, no other case, and only the endpoint's methods.
GET {{base}}/api/projects/
HTTP 404
[Asserts]
header "Content-Type" == "application/json; charset=utf-8"
jsonpath "$.error.code" == "not_found"

GET {{base}}/API/projects
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"

DELETE {{base}}/api/projects
HTTP 404
[Asserts]
header "Content-Type" == "application/json; charset=utf-8"
jsonpath "$.error.code" == "not_found"

OPTIONS {{base}}/api/projects
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"

GET {{base}}/
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"

GET {{base}}/api/projects/not-a-uuid
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"

GET {{base}}/api/projects/{{newUuid}}
HTTP 404
[Asserts]
jsonpath "$.error.code" == "not_found"

POST {{base}}/api/auth/register
Content-Type: application/json
```
{"email": 
```
HTTP 400
[Asserts]
jsonpath "$.error.code" == "invalid_json"
jsonpath "$.error.message" == "The request body is not valid JSON."

# A body that is JSON but not an object is invalid too.
POST {{base}}/api/auth/register
Content-Type: application/json
`[1, 2]`
HTTP 400
[Asserts]
jsonpath "$.error.code" == "invalid_json"

# Malformed JSON is reported before missing authentication.
POST {{base}}/api/projects
Content-Type: application/json
`{`
HTTP 400

POST {{base}}/api/projects
{"name": "Unauthenticated"}
HTTP 401
[Asserts]
jsonpath "$.error.code" == "unauthorized"
jsonpath "$.error.message" == "Authentication is required."

POST {{base}}/api/projects
Authorization: Bearer not-a-token
{"name": "Bad token"}
HTTP 401
