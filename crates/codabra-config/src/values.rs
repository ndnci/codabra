//! Value shapes that accept a short and a long form.

use std::fmt;

use schemars::JsonSchema;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

/// Implements `Deserialize` for `enum $ty { Short(String), Full($detail) }`, keeping the
/// detailed error messages of `$detail` (an untagged enum would replace them with "did not match
/// any variant").
macro_rules! string_or_struct {
    ($ty:ident, $detail:ty, $expecting:literal) => {
        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct ShortOrFull;
                impl<'de> serde::de::Visitor<'de> for ShortOrFull {
                    type Value = $ty;
                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str($expecting)
                    }
                    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<$ty, E> {
                        Ok($ty::Short(value.to_owned()))
                    }
                    fn visit_map<M: serde::de::MapAccess<'de>>(self, map: M) -> Result<$ty, M::Error> {
                        <$detail as serde::Deserialize>::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                            .map(|detail| $ty::Full(detail.into()))
                    }
                }
                deserializer.deserialize_any(ShortOrFull)
            }
        }
    };
}
pub(crate) use string_or_struct;

/// A scalar written in a file: the source of an expression (a string), or a literal number,
/// boolean or `null`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Scalar {
    String(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Null(()),
}

impl Scalar {
    /// The scalar written as an expression: strings are expression sources, other scalars are
    /// literals.
    pub fn to_source(&self) -> String {
        match self {
            Scalar::String(source) => source.clone(),
            Scalar::Int(value) => value.to_string(),
            Scalar::Float(value) if value.fract() == 0.0 && value.is_finite() => format!("{value:.1}"),
            Scalar::Float(value) => value.to_string(),
            Scalar::Bool(value) => value.to_string(),
            Scalar::Null(()) => "null".into(),
        }
    }
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ScalarVisitor;
        impl<'de> Visitor<'de> for ScalarVisitor {
            type Value = Scalar;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an expression (a string), a number, a boolean or null")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Scalar, E> {
                Ok(Scalar::String(value.to_owned()))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Scalar, E> {
                Ok(Scalar::Int(value))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Scalar, E> {
                i64::try_from(value).map(Scalar::Int).map_err(|_| E::custom("integer too large"))
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Scalar, E> {
                Ok(Scalar::Float(value))
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Scalar, E> {
                Ok(Scalar::Bool(value))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Scalar, E> {
                Ok(Scalar::Null(()))
            }
            fn visit_none<E: de::Error>(self) -> Result<Scalar, E> {
                Ok(Scalar::Null(()))
            }
        }
        deserializer.deserialize_any(ScalarVisitor)
    }
}

/// One string or a list of strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn to_vec(&self) -> Vec<String> {
        match self {
            OneOrMany::One(value) => vec![value.clone()],
            OneOrMany::Many(values) => values.clone(),
        }
    }
}

impl<'de> Deserialize<'de> for OneOrMany {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OneOrManyVisitor;
        impl<'de> Visitor<'de> for OneOrManyVisitor {
            type Value = OneOrMany;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string or a list of strings")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(value.to_owned()))
            }
            fn visit_seq<S: SeqAccess<'de>>(self, seq: S) -> Result<OneOrMany, S::Error> {
                Vec::<String>::deserialize(de::value::SeqAccessDeserializer::new(seq)).map(OneOrMany::Many)
            }
        }
        deserializer.deserialize_any(OneOrManyVisitor)
    }
}

/// `true`, `false`, or a list of names the setting applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum BoolOrList {
    Bool(bool),
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for BoolOrList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BoolOrListVisitor;
        impl<'de> Visitor<'de> for BoolOrListVisitor {
            type Value = BoolOrList;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("true, false or a list of names")
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<BoolOrList, E> {
                Ok(BoolOrList::Bool(value))
            }
            fn visit_seq<S: SeqAccess<'de>>(self, seq: S) -> Result<BoolOrList, S::Error> {
                Vec::<String>::deserialize(de::value::SeqAccessDeserializer::new(seq)).map(BoolOrList::List)
            }
            fn visit_map<M: MapAccess<'de>>(self, _map: M) -> Result<BoolOrList, M::Error> {
                Err(de::Error::invalid_type(de::Unexpected::Map, &self))
            }
        }
        deserializer.deserialize_any(BoolOrListVisitor)
    }
}

/// Deserializes a map, rejecting a key written twice (YAML and JSON parsers keep the last one
/// silently).
pub(crate) fn unique_keys<'de, D, V>(deserializer: D) -> Result<indexmap::IndexMap<String, V>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    struct UniqueKeys<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for UniqueKeys<V> {
        type Value = indexmap::IndexMap<String, V>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut values = indexmap::IndexMap::with_capacity(map.size_hint().unwrap_or(0));
            while let Some(key) = map.next_key::<String>()? {
                if values.contains_key(&key) {
                    return Err(de::Error::custom(format_args!("duplicate key `{key}`")));
                }
                let value = map.next_value()?;
                values.insert(key, value);
            }
            Ok(values)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(indexmap::IndexMap::new())
        }
    }
    deserializer.deserialize_map(UniqueKeys(std::marker::PhantomData))
}

/// Distinguishes a key written with a `null` value (`Some(None)`) from a missing key (`None`),
/// with `#[serde(default)]`.
pub(crate) fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
