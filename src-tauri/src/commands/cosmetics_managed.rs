//! Forge discovers mods from its mods folder. Only the launcher-owned file
//! is changed; the ownership hash prevents overwriting or deleting user data.
use std::path::Path;
use sha2::{Digest, Sha256};
use crate::error::AppResult;

pub(crate) const FILE: &str = "spectra-launcher-cosmetics.jar";

pub(crate) fn is_mod(name: &str) -> bool {
    name.strip_suffix(".disabled").unwrap_or(name).eq_ignore_ascii_case(FILE)
}

pub(crate) fn is_private_path(relative: &str) -> bool {
    let relative = relative.replace('\\', "/").to_ascii_lowercase();
    relative.strip_prefix("mods/").is_some_and(is_mod) || relative == "config/spectra-cosmetics.json"
        // Published cosmetics the mod fetched, a copy of what anyone can download again.
        || relative.starts_with("spectra-cosmetics-cache/")
}

pub(crate) fn update(game: &Path, marker: &Path, bytes: Option<&[u8]>) -> AppResult<()> {
    let path = game.join("mods").join(FILE);
    let disabled = path.with_extension("jar.disabled");
    let owned: Vec<String> = std::fs::read(marker).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let digest = |data: &[u8]| format!("{:x}", Sha256::digest(data));
    for candidate in [&path, &disabled] {
        if candidate.exists() && !owned.contains(&digest(&std::fs::read(candidate)?)) {
            return Err(format!("The reserved file {} was changed outside the launcher; move or rename it before launching", candidate.display()).into());
        }
    }
    if let Some(bytes) = bytes {
        let next = digest(bytes);
        if std::fs::read(&path).ok().as_deref() == Some(bytes) && !disabled.exists() { return Ok(()); }
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::create_dir_all(marker.parent().unwrap())?;
        let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&temporary, bytes)?;
        let mut allowed = owned;
        if !allowed.contains(&next) { allowed.push(next.clone()); }
        // Either complete jar remains recognized after an interrupted update.
        std::fs::write(marker, serde_json::to_vec(&allowed)?)?;
        for candidate in [&path, &disabled] { if candidate.exists() { std::fs::remove_file(candidate)?; } }
        std::fs::rename(&temporary, &path)?;
        std::fs::write(marker, serde_json::to_vec(&vec![next])?)?;
    } else {
        for candidate in [&path, &disabled] { if candidate.exists() { std::fs::remove_file(candidate)?; } }
        if marker.exists() { std::fs::remove_file(marker)?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manages_only_its_own_jar_and_cleans_up_after_loader_or_wardrobe_changes() {
        let dir = std::env::temp_dir().join(format!("spectra-cosmetics-{}", uuid::Uuid::new_v4()));
        let game = dir.join("minecraft"); let marker = dir.join("owned.json");
        update(&game, &marker, Some(b"first")).unwrap();
        let path = game.join("mods").join(FILE);
        std::fs::write(game.join("mods/user.jar"), b"user").unwrap();
        update(&game, &marker, Some(b"second")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        std::fs::rename(&path, path.with_extension("jar.disabled")).unwrap();
        update(&game, &marker, None).unwrap();
        assert!(!path.exists() && !path.with_extension("jar.disabled").exists() && !marker.exists());
        assert_eq!(std::fs::read(game.join("mods/user.jar")).unwrap(), b"user");
        std::fs::write(&path, b"not owned").unwrap();
        assert!(update(&game, &marker, Some(b"third")).is_err());
        assert!(update(&game, &marker, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"not owned");
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(game.join("mods/user.jar")).unwrap();
        std::fs::remove_dir(game.join("mods")).unwrap();
        std::fs::remove_dir(&game).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn personal_cosmetics_never_enter_export_or_sync() {
        for path in ["mods/spectra-launcher-cosmetics.jar", "mods/spectra-launcher-cosmetics.jar.disabled", "config/spectra-cosmetics.json"] {
            assert!(is_private_path(path));
            assert!(is_private_path(&path.replace('/', "\\")));
        }
        assert!(!is_private_path("mods/my-cosmetics.jar"));
        assert!(!is_private_path("config/spectra-cosmetics/my_hat/geometry.json"));
        let root = std::env::temp_dir().join(format!("spectra-cosmetics-export-{}", uuid::Uuid::new_v4()));
        let game = root.join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::create_dir_all(game.join("config")).unwrap();
        for (path, bytes) in [(format!("mods/{FILE}"), "launcher"), ("mods/user.jar".into(), "user"),
            ("config/spectra-cosmetics.json".into(), "personal wardrobe"), ("config/public.json".into(), "setting")] {
            std::fs::write(game.join(path), bytes).unwrap();
        }
        std::fs::create_dir_all(game.join("spectra-cosmetics-cache")).unwrap();
        std::fs::write(game.join("spectra-cosmetics-cache/a.spectra-cosmetic"), "cached").unwrap();
        let output = root.join("export.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&output).unwrap());
        // Even explicitly including the internal paths cannot put them into a
        // shared pack. Unrelated user mods and settings remain exportable.
        let filter = super::super::import::ExportFilter::new(vec![format!("mods/{FILE}"), "config/spectra-cosmetics.json".into()], vec![]);
        super::super::modrinth::add_overrides(&mut zip, &game, "", "overrides/", &filter, &std::collections::HashSet::new(), true,
            zip::write::SimpleFileOptions::default(), &mut |_, _| {}).unwrap();
        zip.finish().unwrap();
        let zip = zip::ZipArchive::new(std::fs::File::open(&output).unwrap()).unwrap();
        let mut names: Vec<_> = zip.file_names().collect(); names.sort();
        assert_eq!(names, ["overrides/config/public.json", "overrides/mods/user.jar"]);
        drop(zip);
        assert_eq!(std::fs::read_to_string(game.join(format!("mods/{FILE}"))).unwrap(), "launcher");
        for path in [format!("mods/{FILE}"), "mods/user.jar".into(), "config/spectra-cosmetics.json".into(), "config/public.json".into()] {
            std::fs::remove_file(game.join(path)).unwrap();
        }
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir_all(game.join("spectra-cosmetics-cache")).unwrap();
        std::fs::remove_dir(game.join("mods")).unwrap();
        std::fs::remove_dir(game.join("config")).unwrap();
        std::fs::remove_dir(game).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
