//! Слова, которые говорит сам сервер: уведомления и ответы бота. Сайт свои слова берёт из остальных файлов `locales/`.

use std::{collections::HashMap, sync::LazyLock};

type Words = HashMap<String, String>;

static BOOKS: LazyLock<[(&'static str, Words); 3]> = LazyLock::new(|| {
    // Файлы проверяет `make languages`, а тест ниже — что они читаются
    let read = |text: &str| serde_json::from_str(text).unwrap_or_default();
    [
        ("ru", read(include_str!("../../../locales/ru/server.json"))),
        ("uk", read(include_str!("../../../locales/uk/server.json"))),
        ("en", read(include_str!("../../../locales/en/server.json"))),
    ]
});

/// Фраза на языке человека с подставленными `{name}`.
pub fn say(lang: &str, key: &str, set: &[(&str, &str)]) -> String {
    let find = |l: &str| BOOKS.iter().find(|(name, _)| *name == l).and_then(|(_, b)| b.get(key));
    let text = find(lang).or_else(|| find("ru")).map_or(key, String::as_str);
    set.iter().fold(text.to_string(), |t, (name, value)| t.replace(&format!("{{{name}}}"), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_same_words() {
        let keys = |i: usize| {
            let mut k: Vec<_> = BOOKS[i].1.keys().collect();
            k.sort();
            k
        };
        assert!(!keys(0).is_empty() && keys(0) == keys(1) && keys(0) == keys(2));
        assert_eq!(say("en", "friend.request.title", &[("name", "Лев")]), "Лев wants to be friends");
        assert_eq!(say("??", "нет такого", &[]), "нет такого");
    }
}
