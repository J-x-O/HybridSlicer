//! Plugin packages: a `.hsplugin` file is a zip of a folder with `manifest.json` and the files the
//! plugin needs (a WebAssembly module, a program per system, or a Python script with its
//! modules). Installed, it is unpacked to `plugins/<id>/`. The hash of a package covers every
//! file in it, so a grant or a running program belongs to exactly those files.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The file name ending of a plugin package.
pub const EXTENSION: &str = "hsplugin";
/// The most files a package may hold.
const MAX_FILES: usize = 20_000;
/// The most bytes a package may unpack to.
const MAX_BYTES: u64 = 2 << 30;

/// Whether this file is a plugin package, by its name.
pub fn is_package_file(path: &Path) -> bool {
    path.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION))
}

/// Whether a folder looks like an unpacked package.
pub fn is_package_folder(dir: &Path) -> bool {
    dir.join("manifest.json").is_file()
}

/// Names a package leaves out: hidden files and Python's caches, which change on their own.
fn skipped(name: &str) -> bool {
    name.starts_with('.') || name == "__pycache__"
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && name != ".." && !name.contains(['/', '\\', '\0']) && !name.chars().any(char::is_control)
}

/// Every file in an unpacked package, as `(path relative to it with `/`, size)`, sorted.
pub fn list(dir: &Path) -> Result<Vec<(String, u64)>, String> {
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut todo = vec![(dir.to_path_buf(), String::new())];
    while let Some((at, rel)) = todo.pop() {
        let rd = std::fs::read_dir(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        for e in rd {
            let e = e.map_err(|e| e.to_string())?;
            let name = e.file_name().to_string_lossy().into_owned();
            if skipped(&name) {
                continue;
            }
            if !safe_name(&name) {
                return Err(format!("The package holds a file whose name can't be used: {name:?}."));
            }
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let ty = e.file_type().map_err(|e| e.to_string())?;
            if ty.is_symlink() {
                return Err(format!("The package holds a link ({path}); a package holds only files and folders."));
            } else if ty.is_dir() {
                todo.push((e.path(), path));
            } else {
                let n = e.metadata().map_err(|e| e.to_string())?.len();
                total += n;
                out.push((path, n));
            }
            if out.len() > MAX_FILES || total > MAX_BYTES {
                return Err(format!("The package is larger than {MAX_FILES} files or {} GiB.", MAX_BYTES >> 30));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The package's `manifest.json`.
pub fn read_manifest(dir: &Path) -> Result<Vec<u8>, String> {
    let file = dir.join("manifest.json");
    let meta = std::fs::metadata(&file).map_err(|_| format!("{} has no manifest.json.", dir.display()))?;
    if meta.len() as usize > super::manifest::MAX_MANIFEST {
        return Err("The manifest is longer than 64 KiB.".into());
    }
    std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))
}

/// The SHA-256 of a package, in hex: each file's path, a zero byte, its length and its bytes, in
/// the order of [`list`].
pub fn hash(dir: &Path, files: &[(String, u64)]) -> Result<String, String> {
    let mut h = Sha256::new();
    for (path, _) in files {
        let bytes = std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))?;
        h.update(path.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Unpacks a `.hsplugin` zip into `target`, which must not exist yet. A package may hold its
/// files in one folder at the top (as zipping a folder makes it); that folder is left out.
pub fn unpack(bytes: &[u8], target: &Path) -> Result<(), String> {
    let limits = craft_zip::Limits { max_entries: MAX_FILES as u64, max_total_bytes: MAX_BYTES };
    let mut zip = craft_zip::Archive::open(bytes, limits).map_err(|e| format!("This isn't a readable plugin package: {e}"))?;
    if zip.has_duplicate_names() || zip.has_traversal_component() {
        return Err("The plugin package holds names that repeat or point outside it.".into());
    }
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let name = zip.entry_name(i).map_err(|e| e.to_string())?.ok_or("The plugin package holds a name that points outside it.")?;
        if zip.entry_is_symlink(i).map_err(|e| e.to_string())?.unwrap_or(false) {
            return Err(format!("The plugin package holds a link ({name}); a package holds only files and folders."));
        }
        if !zip.entry_is_dir(i).map_err(|e| e.to_string())?.unwrap_or(false) {
            entries.push((i, name));
        }
    }
    // One folder around everything, as zipping a folder gives: take it off.
    let top = entries.first().and_then(|(_, n)| n.split_once('/').map(|(t, _)| format!("{t}/")));
    let strip = top.filter(|t| entries.iter().all(|(_, n)| n.starts_with(t.as_str())) && !entries.iter().any(|(_, n)| n == "manifest.json"));
    std::fs::create_dir_all(target).map_err(|e| format!("{}: {e}", target.display()))?;
    for (i, name) in entries {
        let rel = strip.as_deref().and_then(|t| name.strip_prefix(t)).unwrap_or(&name);
        if rel.split('/').any(skipped) {
            continue;
        }
        if !rel.split('/').all(safe_name) {
            return Err(format!("The plugin package holds a file whose name can't be used: {name:?}."));
        }
        let data = zip.read_index(i, MAX_BYTES).map_err(|e| e.to_string())?.unwrap_or_default();
        let out = target.join(rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&out, &data).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    if !is_package_folder(target) {
        return Err("The plugin package has no manifest.json.".into());
    }
    Ok(())
}

/// Copies an unpacked package into `target`, which must not exist yet.
fn copy(src: &Path, target: &Path) -> Result<(), String> {
    for (rel, _) in list(src)? {
        let out = target.join(&rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::copy(src.join(&rel), &out).map_err(|e| format!("{rel}: {e}"))?;
    }
    Ok(())
}

/// Makes a native plugin's program runnable after unpacking (zip files keep no such mark here).
pub fn make_runnable(dir: &Path, manifest: &super::manifest::Manifest) {
    #[cfg(unix)]
    if manifest.runtime.kind == super::manifest::RuntimeKind::Native {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(entry) = manifest.runtime.entry_here() {
            let _ = std::fs::set_permissions(dir.join(entry), std::fs::Permissions::from_mode(0o755));
        }
    }
    #[cfg(not(unix))]
    let _ = (dir, manifest);
}

/// Puts a package (a `.hsplugin` file or a folder) into `target`, replacing what was there.
/// It is unpacked next to `target` first and moved into place only when it is complete.
pub fn place(src: &Path, target: &Path) -> Result<(), String> {
    let parent = target.parent().ok_or("no folder to install into")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let fresh = parent.join(format!(".{name}.new"));
    let _ = std::fs::remove_dir_all(&fresh);
    let filled = if src.is_dir() {
        copy(src, &fresh)
    } else {
        std::fs::read(src).map_err(|e| format!("{}: {e}", src.display())).and_then(|b| unpack(&b, &fresh))
    };
    if let Err(e) = filled {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(e);
    }
    if let Ok(m) = read_manifest(&fresh).and_then(|t| super::manifest::Manifest::parse(&t)) {
        make_runnable(&fresh, &m);
    }
    let old = parent.join(format!(".{name}.old"));
    let _ = std::fs::remove_dir_all(&old);
    if target.exists() {
        std::fs::rename(target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    if let Err(e) = std::fs::rename(&fresh, target) {
        let _ = std::fs::rename(&old, target);
        return Err(format!("{}: {e}", target.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Unpacks a `.hsplugin` file to a folder of its own in the temporary folder, named by the
/// file's hash, for a plugin used without installing it (`--plugin-run`, `--plugin-check`).
pub fn unpack_for_run(file: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let hash: String = Sha256::digest(&bytes).iter().take(12).map(|b| format!("{b:02x}")).collect();
    let dir = std::env::temp_dir().join("hybridslicer-plugins").join(hash);
    if !is_package_folder(&dir) {
        let _ = std::fs::remove_dir_all(&dir);
        place(file, &dir)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = craft_zip::Writer::new();
        for (n, b) in files {
            w.add(n, b, craft_zip::Compression::Deflated).unwrap();
        }
        w.finish().unwrap()
    }

    #[test]
    fn packages_unpack_hash_and_list_in_order() {
        let tmp = std::env::temp_dir().join(format!("hs-package-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        // Zipped with its folder around it, plus a cache that must be left out.
        let z = zip_of(&[("p/manifest.json", b"{}"), ("p/lib/a.py", b"x = 1"), ("p/__pycache__/a.pyc", b"junk")]);
        let a = tmp.join("a");
        unpack(&z, &a).unwrap();
        let files = list(&a).unwrap();
        assert_eq!(files, vec![("lib/a.py".to_string(), 5), ("manifest.json".to_string(), 2)]);
        // The same files give the same hash; one changed byte gives another.
        let b = tmp.join("b");
        unpack(&zip_of(&[("manifest.json", b"{}"), ("lib/a.py", b"x = 1")]), &b).unwrap();
        assert_eq!(hash(&a, &files).unwrap(), hash(&b, &list(&b).unwrap()).unwrap());
        std::fs::write(b.join("lib/a.py"), b"x = 2").unwrap();
        assert_ne!(hash(&a, &files).unwrap(), hash(&b, &list(&b).unwrap()).unwrap());
        // Placing replaces what was there, all at once.
        let target = tmp.join("plugins/x");
        place(&a, &target).unwrap();
        place(&b, &target).unwrap();
        assert_eq!(std::fs::read(target.join("lib/a.py")).unwrap(), b"x = 2");
        assert!(!tmp.join("plugins/.x.new").exists() && !tmp.join("plugins/.x.old").exists());
        // A zip without a manifest is refused, and leaves nothing behind.
        assert!(place(&write(&tmp, "bad.hsplugin", &zip_of(&[("a.py", b"")])), &tmp.join("plugins/y")).is_err());
        assert!(!tmp.join("plugins/y").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}
