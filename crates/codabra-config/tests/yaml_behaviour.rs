//! YAML behaviours the format relies on.

use std::path::Path;

use codabra_config::{Document, EndpointSpec, FieldSpec, ProjectFile, Scalar, parse};

#[test]
fn duplicate_keys_are_rejected() {
    let error = parse::<Document>(Path::new("a.yml"), "models:\n  User:\n    fields: { a: string }\n  User:\n    fields: { b: string }\n")
        .unwrap_err();
    assert!(error.message.contains("duplicate"), "{error}");
}

#[test]
fn short_and_long_forms_are_both_accepted() {
    let document: Document = parse(
        Path::new("a.yml"),
        "models:\n  User:\n    fields:\n      name: string\n      email: { type: string, unique: true, rules: [email, { min_length: 3 }] }\nendpoints:\n  GET /api/users: list User\n  POST /api/users: { create: User, auth: true }\n",
    )
    .unwrap();
    let fields = &document.models["User"].fields;
    assert_eq!(fields["name"], FieldSpec::Short("string".into()));
    assert!(matches!(&fields["email"], FieldSpec::Full(detail) if detail.unique && detail.rules.len() == 2));
    assert_eq!(document.endpoints["GET /api/users"], EndpointSpec::Short("list User".into()));
    assert!(matches!(&document.endpoints["POST /api/users"], EndpointSpec::Full(detail) if detail.auth));
}

#[test]
fn scalars_keep_their_yaml_type() {
    let document: Document = parse(
        Path::new("a.yml"),
        "functions:\n  F:\n    steps:\n      - let: { a: 1, b: 2.5, c: true, d: user.id, e: null }\n      - return: null\n",
    )
    .unwrap();
    let steps = &document.functions["F"].steps;
    let values: Vec<_> = steps[0].let_.as_ref().unwrap().values().cloned().collect();
    assert_eq!(values, [Scalar::Int(1), Scalar::Float(2.5), Scalar::Bool(true), Scalar::String("user.id".into()), Scalar::Null(())]);
    assert_eq!(steps[1].return_, Some(None));
}

#[test]
fn the_project_file_requires_a_version() {
    let error = parse::<ProjectFile>(Path::new("codabra.yml"), "name: x\n").unwrap_err();
    assert!(error.message.contains("missing field `version`"), "{error}");
}

#[test]
fn wrong_value_types_name_the_expected_shape() {
    let error = parse::<Document>(Path::new("a.yml"), "models:\n  User:\n    fields:\n      email: 3\n").unwrap_err();
    assert_eq!(error.path.as_deref(), Some("models.User.fields.email"));
    assert!(error.message.contains("a type name or a field definition"), "{error}");
}
