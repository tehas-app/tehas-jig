//! Small helpers: hashing, reading and writing files, relative paths.

use std::path::{Component, Path};

use sha2::{Digest, Sha256};

use crate::{Fail, fail};

pub fn sha256(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn read(path: &Path) -> Result<String, Fail> {
    std::fs::read_to_string(path).map_err(|e| fail(format!("{}: {e}", path.display())))
}

/// The file's text, or None when it does not exist.
pub fn read_opt(path: &Path) -> Result<Option<String>, Fail> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(format!("{}: {e}", path.display()))),
    }
}

/// Writes through a temporary file in the same folder, then renames.
pub fn write(path: &Path, text: &str) -> Result<(), Fail> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| fail(format!("{}: {e}", dir.display())))?;
    }
    let tmp = path.with_extension(format!(
        "{}.jig-tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    std::fs::write(&tmp, text).map_err(|e| fail(format!("{}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| fail(format!("{}: {e}", path.display())))
}

/// A path written in a jig or spec: relative, with `/`, no `..`, no `.`
/// segments, nothing empty.
pub fn check_rel(path: &str) -> Result<(), String> {
    if path.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!(
            "{path:?} may not hold spaces or control characters"
        ));
    }
    if path.is_empty() || path.contains('\\') || path.starts_with('/') {
        return Err(format!(
            "{path:?} is not a relative path with / between folders"
        ));
    }
    for c in Path::new(path).components() {
        match c {
            Component::Normal(s) if !s.is_empty() => {}
            _ => return Err(format!("{path:?} may not use .., ., or an empty folder")),
        }
    }
    if path
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(format!("{path:?} may not use .., ., or an empty folder"));
    }
    Ok(())
}

/// One final newline, LF only.
pub fn normalise(text: &str) -> String {
    let t = text.replace("\r\n", "\n");
    let t = t.trim_end_matches('\n');
    format!("{t}\n")
}

/// Relative paths of every file under `root`, `/`-separated and sorted,
/// leaving out .git, target and node_modules.
pub fn walk(root: &Path) -> Result<Vec<String>, Fail> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = std::fs::read_dir(&dir).map_err(|e| fail(format!("{}: {e}", dir.display())))?;
        for entry in rd {
            let entry = entry.map_err(|e| fail(format!("{}: {e}", dir.display())))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let ft = entry
                .file_type()
                .map_err(|e| fail(format!("{}: {e}", entry.path().display())))?;
            if ft.is_dir() {
                if !matches!(name.as_ref(), ".git" | "target" | "node_modules") {
                    stack.push(entry.path());
                }
            } else if ft.is_file()
                && let Ok(rel) = entry.path().strip_prefix(root)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_inside_the_repository() {
        for good in ["x", "x/y.rs", ".tehas/jigs", "x/..y"] {
            assert!(check_rel(good).is_ok(), "{good}");
        }
        for bad in [
            "", "/x", "x\\y", "..", "../x", "x/../y", ".", "./x", "x/./y", "x//y", "x/", "x y",
            "x\ty", "x\u{7}y",
        ] {
            assert!(check_rel(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_a_missing_file_reads_as_none() {
        let dir = std::env::temp_dir();
        assert!(
            read_opt(&dir.join("tehas-jig-no-such-file"))
                .unwrap()
                .is_none()
        );
        // A folder is there but is no text: an error, not a missing file.
        assert!(read_opt(&dir).is_err());
    }
}
