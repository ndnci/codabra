# Accounts: sign-up, sign-in, sessions.
POST {{base}}/api/auth/register
{"email": "ada-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 201
[Captures]
token: jsonpath "$.token"
email: jsonpath "$.account.email"
id: jsonpath "$.account.id"
createdAt: jsonpath "$.account.createdAt"
[Asserts]
jsonpath "$.token" matches "^[A-Za-z0-9_-]{43}$"
jsonpath "$.account.id" matches "^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$"
jsonpath "$.account.password" not exists
jsonpath "$.account.createdAt" matches "^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}\\.\\d{3}Z$"
jsonpath "$.account.updatedAt" == {{createdAt}}
jsonpath "$.account.*" count == 4

GET {{base}}/api/auth/me
Authorization: Bearer {{token}}
HTTP 200
[Asserts]
jsonpath "$.id" == {{id}}
jsonpath "$.email" == {{email}}

# The identifier is unique, compared without letter case.
POST {{base}}/api/auth/register
{"email": "{{email}}", "password": "another password"}
HTTP 409

POST {{base}}/api/auth/register
{"email": "ADA-{{id}}@EXAMPLE.COM", "password": "another password"}
HTTP 201

POST {{base}}/api/auth/register
{"email": "ada-{{id}}@example.com", "password": "another password"}
HTTP 409
[Asserts]
jsonpath "$.error.code" == "conflict"
jsonpath "$.error.message" == "A record with this value already exists."
jsonpath "$.error.fields.email[0]" == "is already taken"

# Every invalid field is reported at once, with the messages of its rules.
POST {{base}}/api/auth/register
{"email": "not an email", "password": "short", "nickname": "x"}
HTTP 422
[Asserts]
jsonpath "$.error.code" == "validation_failed"
jsonpath "$.error.message" == "The request is invalid."
jsonpath "$.error.fields.email" count == 1
jsonpath "$.error.fields.email[0]" == "must be a valid email address"
jsonpath "$.error.fields.password" count == 1
jsonpath "$.error.fields.password[0]" == "must be at least 8 characters long"
jsonpath "$.error.fields.nickname" count == 1
jsonpath "$.error.fields.nickname[0]" == "is not allowed"

# The error body is written byte for byte alike by every target: code, message, then the fields
# in byte order of their names.
POST {{base}}/api/auth/register
{}
HTTP 422
[Asserts]
body == "{\"error\":{\"code\":\"validation_failed\",\"message\":\"The request is invalid.\",\"fields\":{\"email\":[\"is required\"],\"password\":[\"is required\"]}}}"

POST {{base}}/api/auth/login
{"email": "{{email}}", "password": "wrong password"}
HTTP 401
[Asserts]
jsonpath "$.error.code" == "invalid_credentials"
jsonpath "$.error.message" == "The identifier or the password is incorrect."

POST {{base}}/api/auth/login
{"email": "nobody-{{newUuid}}@example.com", "password": "correct horse"}
HTTP 401
[Asserts]
jsonpath "$.error.code" == "invalid_credentials"

POST {{base}}/api/auth/login
{"email": 42}
HTTP 422
[Asserts]
jsonpath "$.error.fields.email" count == 1
jsonpath "$.error.fields.email[0]" == "must be a string"
jsonpath "$.error.fields.password" count == 1
jsonpath "$.error.fields.password[0]" == "is required"

POST {{base}}/api/auth/login
{"email": "ADA-{{id}}@example.com", "password": "another password"}
HTTP 200

POST {{base}}/api/auth/login
{"email": "{{email}}", "password": "correct horse"}
HTTP 200
[Captures]
second: jsonpath "$.token"
[Asserts]
jsonpath "$.account.id" == {{id}}

POST {{base}}/api/auth/logout
Authorization: Bearer {{second}}
HTTP 204
[Asserts]
bytes count == 0

GET {{base}}/api/auth/me
Authorization: Bearer {{second}}
HTTP 401

# The first session is still valid.
GET {{base}}/api/auth/me
Authorization: Bearer {{token}}
HTTP 200

GET {{base}}/api/auth/me
HTTP 401
