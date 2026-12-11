//! Name conversions shared by the compiler and the targets.
//!
//! Configuration names are PascalCase (models, enums, functions, policies) or camelCase
//! (fields, parameters, variables), so that each convention below is derived unambiguously.

/// Splits `BlogPost`, `blogPost`, `blog_post` or `blog-post` into lowercase words.
pub fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let characters: Vec<char> = name.chars().collect();
    for (index, &character) in characters.iter().enumerate() {
        if character == '_' || character == '-' || character == ' ' {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let boundary = character.is_uppercase()
            && !current.is_empty()
            && (characters[index - 1].is_lowercase()
                || characters[index - 1].is_ascii_digit()
                || characters.get(index + 1).is_some_and(|next| next.is_lowercase()));
        if boundary {
            words.push(std::mem::take(&mut current));
        }
        current.extend(character.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

pub fn snake_case(name: &str) -> String {
    words(name).join("_")
}

pub fn kebab_case(name: &str) -> String {
    words(name).join("-")
}

pub fn camel_case(name: &str) -> String {
    let words = words(name);
    let mut out = String::new();
    for (index, word) in words.iter().enumerate() {
        if index == 0 { out.push_str(word) } else { out.push_str(&capitalize(word)) }
    }
    out
}

pub fn pascal_case(name: &str) -> String {
    words(name).iter().map(|word| capitalize(word)).collect()
}

fn capitalize(word: &str) -> String {
    let mut characters = word.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// English plural of the last word of a name: `Category` → `Categories`.
pub fn plural(name: &str) -> String {
    let lower = name.to_lowercase();
    let ends_with_consonant_y = lower.ends_with('y') && !matches!(lower.chars().rev().nth(1), Some('a' | 'e' | 'i' | 'o' | 'u'));
    if ends_with_consonant_y {
        format!("{}ies", &name[..name.len() - 1])
    } else if ["s", "x", "z", "ch", "sh"].iter().any(|suffix| lower.ends_with(suffix)) {
        format!("{name}es")
    } else {
        format!("{name}s")
    }
}

/// Table name of a model: `BlogPost` → `blog_posts`.
pub fn table_name(model: &str) -> String {
    snake_case(&plural(model))
}

/// Path segment of a model's collection: `BlogPost` → `blog-posts`.
pub fn collection_segment(model: &str) -> String {
    kebab_case(&plural(model))
}

pub fn is_pascal_case(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|first| first.is_ascii_uppercase()) && characters.all(|character| character.is_ascii_alphanumeric())
}

pub fn is_camel_case(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|first| first.is_ascii_lowercase()) && characters.all(|character| character.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_between_conventions() {
        assert_eq!(snake_case("BlogPost"), "blog_post");
        assert_eq!(snake_case("HTTPServer2Go"), "http_server2_go");
        assert_eq!(kebab_case("createdAt"), "created-at");
        assert_eq!(camel_case("blog_post"), "blogPost");
        assert_eq!(pascal_case("blog-post"), "BlogPost");
    }

    #[test]
    fn pluralizes_common_endings() {
        assert_eq!(plural("Category"), "Categories");
        assert_eq!(plural("Day"), "Days");
        assert_eq!(plural("Box"), "Boxes");
        assert_eq!(plural("Address"), "Addresses");
        assert_eq!(table_name("BlogPost"), "blog_posts");
        assert_eq!(collection_segment("Category"), "categories");
    }

    #[test]
    fn checks_conventions() {
        assert!(is_pascal_case("User2"));
        assert!(!is_pascal_case("user"));
        assert!(!is_pascal_case("Blog_Post"));
        assert!(is_camel_case("createdAt"));
        assert!(!is_camel_case("CreatedAt"));
    }
}
