//! Identifiers in a pack's conventions.

use codabra_ir::naming;

use crate::pack::Naming;

/// Spells names with a pack's initialisms and reserved words.
#[derive(Debug, Clone, Default)]
pub struct Names {
    initialisms: Vec<String>,
    reserved: Vec<String>,
}

impl Names {
    pub fn new(naming: &Naming) -> Names {
        Names { initialisms: naming.initialisms.iter().map(|word| word.to_lowercase()).collect(), reserved: naming.reserved.clone() }
    }

    fn word(&self, word: &str) -> String {
        if self.initialisms.iter().any(|initialism| initialism == word) {
            return word.to_uppercase();
        }
        let mut characters = word.chars();
        match characters.next() {
            Some(first) => first.to_uppercase().chain(characters).collect(),
            None => String::new(),
        }
    }

    /// `published_at` → `PublishedAt`; with the initialism `id`, `userId` → `UserID`.
    pub fn pascal(&self, name: &str) -> String {
        naming::words(name).iter().map(|word| self.word(word)).collect()
    }

    /// `PublishedAt` → `publishedAt`; with the initialism `id`, `user_id` → `userID`. The first
    /// word stays lowercase.
    pub fn camel(&self, name: &str) -> String {
        let words = naming::words(name);
        let mut out = String::new();
        for (index, word) in words.iter().enumerate() {
            if index == 0 { out.push_str(word) } else { out.push_str(&self.word(word)) }
        }
        out
    }

    /// A local variable: camel case, with a trailing `_` when it is a reserved word.
    pub fn local(&self, name: &str) -> String {
        let local = self.camel(name);
        if self.reserved.contains(&local) { format!("{local}_") } else { local }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go() -> Names {
        Names::new(&Naming { initialisms: vec!["id".into(), "url".into()], reserved: vec!["type".into(), "range".into()] })
    }

    #[test]
    fn applies_initialisms() {
        assert_eq!(go().pascal("resourceId"), "ResourceID");
        assert_eq!(go().pascal("id"), "ID");
        assert_eq!(go().camel("resourceId"), "resourceID");
        assert_eq!(go().camel("id"), "id");
        assert_eq!(go().pascal("websiteUrl"), "WebsiteURL");
    }

    #[test]
    fn escapes_reserved_words() {
        assert_eq!(go().local("type"), "type_");
        assert_eq!(go().local("kind"), "kind");
    }
}
