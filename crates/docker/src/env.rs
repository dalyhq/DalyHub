//! `.env` сервиса. Файл читает и человек, поэтому порядок строк и комментарии остаются на месте.

use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// Значения, которые можно записать без кавычек и понять одинаково в Docker, compose и здесь.
fn quoted(v: &str) -> String {
    let plain = !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-./:@+,=%~".contains(&b));
    if plain || v.is_empty() { v.into() } else { format!("'{}'", v.replace(['\'', '\n', '\r'], "")) }
}
fn unquoted(v: &str) -> &str {
    let v = v.trim();
    ['\'', '"'].iter().find_map(|q| v.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(v)
}

pub fn parse(text: &str) -> Vec<(String, String)> {
    let line = |l: &str| {
        let (k, v) = l.trim().strip_prefix("export ").unwrap_or(l.trim()).split_once('=')?;
        let name = !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        name.then(|| (k.to_string(), unquoted(v).to_string()))
    };
    text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(line).collect()
}

/// Меняет в тексте значения и дописывает недостающие. Чужие строки не трогает.
pub fn merge(text: &str, set: &[(String, String)]) -> String {
    let mut left: Vec<&(String, String)> = set.iter().collect();
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let key = l.split_once('=').map(|(k, _)| k.trim());
        match left.iter().position(|(k, _)| Some(k.as_str()) == key) {
            Some(i) => {
                let (k, v) = left.remove(i);
                out.push(format!("{k}={}", quoted(v)));
            }
            None => out.push(l.into()),
        }
    }
    out.extend(left.into_iter().map(|(k, v)| format!("{k}={}", quoted(v))));
    out.join("\n") + "\n"
}

pub fn path(dir: &Path, slug: &str) -> PathBuf {
    dir.join(slug).join(".env")
}

pub fn read(path: &Path) -> std::io::Result<Vec<(String, String)>> {
    Ok(parse(&std::fs::read_to_string(path)?))
}

/// Пишет рядом и переименовывает: оборванная запись не оставит сервис без паролей.
pub fn write(path: &Path, set: &[(String, String)]) -> std::io::Result<()> {
    let old = std::fs::read_to_string(path)
        .unwrap_or_else(|_| "# Настройки сервиса, который поставил DalyHub. Здесь пароли: никому не показывайте\n".into());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    let mut file = new.open(&part)?;
    file.write_all(merge(&old, set).as_bytes())?;
    file.sync_all()?;
    std::fs::rename(part, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.into(), v.into())
    }

    #[test]
    fn own_lines_change_and_foreign_lines_stay() {
        let text = "# мои настройки\nA=1\nTMDB_KEY=\"мой ключ\"\n";
        let merged = merge(text, &[pair("A", "2"), pair("MEDIA_DIR", "/srv/мои фото")]);
        assert_eq!(merged, "# мои настройки\nA=2\nTMDB_KEY=\"мой ключ\"\nMEDIA_DIR='/srv/мои фото'\n");
        assert_eq!(parse(&merged), [pair("A", "2"), pair("TMDB_KEY", "мой ключ"), pair("MEDIA_DIR", "/srv/мои фото")]);
    }

    #[cfg(unix)]
    #[test]
    fn file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path(), "cinema");
        write(&file, &[pair("A", "1")]).unwrap();
        write(&file, &[pair("B", "2")]).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(read(&file).unwrap(), [pair("A", "1"), pair("B", "2")]);
    }
}
