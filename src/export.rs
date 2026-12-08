//! Exporting a mod as a zip that unzips into the game's `mods/` folder (`mods/<id>/mod.json`): the plan is computed first so the UI
//! can show it (and any warnings) before anything is written. The export does not check the content (maintainer decision).

use std::io::Write;
use std::path::{Path, PathBuf};

/// What an export would contain and what the user should know first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportPlan {
    /// The mod id: `mod.json`'s `id`, else the folder name. It is the zip's one top folder.
    pub id: String,
    pub mod_dir: PathBuf,
    /// Every file that goes in, relative to the mod folder with `/` separators, sorted.
    pub files: Vec<String>,
    /// The size of those files together, in bytes.
    pub bytes: u64,
    /// What is left out: hidden entries (a name starting with a dot: `.git`, `.DS_Store`) and backups (`~`, `.tmp`), relative to
    /// the mod folder, sorted. A hidden folder is one entry; nothing under it is looked at.
    pub left_out: Vec<String>,
    /// Things worth a second look; the export is still allowed.
    pub warnings: Vec<String>,
}

/// One entry at the top of the mod folder, as the export lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopEntry {
    pub name: String,
    /// A folder: the number of files in it that go into the zip. `None`: a file.
    pub files: Option<usize>,
}

impl ExportPlan {
    /// The top of the mod folder: folders (with their file counts) first, then files, each sorted by name.
    pub fn top(&self) -> Vec<TopEntry> {
        let mut folders: Vec<TopEntry> = Vec::new();
        let mut loose = Vec::new();
        for f in &self.files {
            match f.split_once('/') {
                Some((dir, _)) => match folders.last_mut() {
                    Some(e) if e.name == dir => *e.files.get_or_insert(0) += 1,
                    _ => folders.push(TopEntry { name: dir.to_string(), files: Some(1) }),
                },
                None => loose.push(TopEntry { name: f.clone(), files: None }),
            }
        }
        folders.extend(loose);
        folders
    }
}

/// Folders at the top of a mod. A mod's paths mirror the imported game's (the engine lays every file of the mod over the import at
/// the same path, `docs/modding.md` "Your first mod"); the engine publishes no list, so this is what its modding guide names and
/// the editor writes, PROVISIONAL until the engine exposes one. The top folders of the player's import count too.
const MOD_FOLDERS: &[&str] = &["data", "fx", "hud", "maps", "menu", "models", "shaders", "ships", "sound", "textures"];

/// Files at the top of a mod besides the game's own: the mod's details and the usual notes that go with a shared folder (PROVISIONAL).
fn mod_file(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    name == "mod.json" || ["LICENSE", "LICENCE", "README", "CHANGELOG", "CREDITS"].contains(&stem.as_str())
}

fn skipped(name: &str) -> bool {
    name.starts_with('.') || name.ends_with('~') || name.ends_with(".tmp")
}

fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, u64)>, left_out: &mut Vec<String>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        if skipped(&name) {
            left_out.push(rel);
            continue;
        }
        let kind = entry.file_type().map_err(|e| format!("{}: {e}", entry.path().display()))?;
        if kind.is_dir() {
            collect(&entry.path(), &rel, out, left_out)?;
        } else if kind.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push((rel, size));
        }
    }
    Ok(())
}

fn mod_id(mod_dir: &Path) -> String {
    let from_json = std::fs::read(mod_dir.join("mod.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["id"].as_str().map(str::to_string))
        .filter(|id| !id.is_empty() && !id.contains(['/', '\\']) && id != "." && id != "..");
    from_json.unwrap_or_else(|| std::path::absolute(mod_dir).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "mod".into()))
}

/// Up to `max` names joined with ", ", then "and N more".
pub fn some_of(names: &[String], max: usize) -> String {
    let shown = names.iter().take(max).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > max { format!("{shown} and {} more", names.len() - max) } else { shown }
}

/// [`plan_over`] the player's import as the engine finds it (`authoring::base_assets`).
pub fn plan(mod_dir: &Path) -> Result<ExportPlan, String> {
    plan_over(mod_dir, openprocyon::authoring::base_assets().as_deref())
}

/// Lists the files of the mod folder and the warnings. An error when `mod.json` is missing. By maintainer decision the export does
/// not check the content: users are responsible for what they share. It does look at the folder's shape: top folders and files that
/// are not part of a mod's layout (see [`MOD_FOLDERS`]; the top entries of `import`, the player's import, count as part of it) are
/// warned about, since they mean the wrong folder may be a mod (Documents, say).
pub fn plan_over(mod_dir: &Path, import: Option<&Path>) -> Result<ExportPlan, String> {
    if !mod_dir.join("mod.json").is_file() {
        return Err(format!("{} has no mod.json: a mod folder needs one", mod_dir.display()));
    }
    let (mut found, mut left_out) = (Vec::new(), Vec::new());
    collect(mod_dir, "", &mut found, &mut left_out)?;
    found.sort();
    left_out.sort();
    let bytes = found.iter().map(|(_, n)| n).sum();
    let files: Vec<String> = found.into_iter().map(|(f, _)| f).collect();
    let mut warnings = Vec::new();
    // No check that LICENSE is only the editor's notice (`licence::NOTICE_MARKER`): removed by the maintainer, it can come back.
    if !["LICENSE", "LICENSE.txt", "LICENSE.md"].iter().any(|n| files.iter().any(|f| f == n)) {
        warnings.push("no LICENSE file: say under which licence others may use the mod".to_string());
    }
    let imported: Vec<String> =
        import.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned())).collect();
    let known = |name: &str| MOD_FOLDERS.contains(&name) || imported.iter().any(|i| i == name);
    let mut plan = ExportPlan { id: mod_id(mod_dir), mod_dir: mod_dir.to_path_buf(), files, bytes, left_out, warnings };
    let top = plan.top();
    let odd_folders: Vec<String> = top
        .iter()
        .filter(|e| e.files.is_some() && !known(&e.name))
        .map(|e| format!("{}/ ({} file{})", e.name, e.files.unwrap_or(0), if e.files == Some(1) { "" } else { "s" }))
        .collect();
    let odd_files: Vec<String> = top.iter().filter(|e| e.files.is_none() && !mod_file(&e.name) && !known(&e.name)).map(|e| e.name.clone()).collect();
    if !odd_folders.is_empty() {
        plan.warnings.push(format!(
            "folders a mod does not normally hold: {}. The game only reads a mod's files laid out like your game's own (ships/, data/, maps/ ...): is this the right folder?",
            some_of(&odd_folders, 6)
        ));
    }
    if !odd_files.is_empty() {
        plan.warnings.push(format!(
            "files a mod does not normally hold at its top: {}. Besides the game's own files a mod has mod.json and LICENSE there: is this the right folder?",
            some_of(&odd_files, 6)
        ));
    }
    Ok(plan)
}

/// A size in bytes for people: "512 bytes", "3.4 KB", "12.0 MB", "1.2 GB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        0..1024 => format!("{bytes} byte{}", if bytes == 1 { "" } else { "s" }),
        1024..1_048_576 => format!("{:.1} KB", b / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", b / 1_048_576.0),
        _ => format!("{:.1} GB", b / 1_073_741_824.0),
    }
}

/// Writes the zip: every planned file under `<id>/`, sorted, with fixed timestamps and permissions so that two exports of the same
/// folder are byte-identical.
pub fn write_zip(plan: &ExportPlan, out: &Path) -> Result<(), String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", out.display());
    let file = crate::project::guard::create_file(out, None)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default()) // 1980-01-01 00:00:00
        .unix_permissions(0o644);
    let mut files: Vec<&String> = plan.files.iter().collect();
    files.sort();
    for rel in files {
        let bytes = std::fs::read(plan.mod_dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        zip.start_file(format!("{}/{rel}", plan.id), options).map_err(|e| err(&e))?;
        zip.write_all(&bytes).map_err(|e| err(&e))?;
    }
    zip.finish().map_err(|e| err(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-export-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    fn sample(name: &str) -> (PathBuf, PathBuf) {
        let root = tree(name);
        let m = root.join("my_folder");
        put(&m, "mod.json", br#"{"id": "gates", "name": "Gates"}"#);
        put(&m, "LICENSE", b"CC0");
        put(&m, "ships/Ship_X/ship.json", b"{\"a\": 1}");
        put(&m, "maps/z/map.json", b"{}");
        put(&m, ".git/config", b"x");
        put(&m, ".hidden", b"x");
        (root, m)
    }

    #[test]
    fn plan_lists_sorted_files_skips_dot_entries_and_names_the_id() {
        let (root, m) = sample("plan");
        let p = plan_over(&m, None).unwrap();
        assert_eq!(p.id, "gates");
        assert_eq!(p.files, ["LICENSE", "maps/z/map.json", "mod.json", "ships/Ship_X/ship.json"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_counts_files_and_bytes_and_lists_the_top_and_what_is_left_out() {
        let (root, m) = sample("top");
        put(&m, "backup~", b"x");
        put(&m, "ships/Ship_X/.DS_Store", b"x");
        let p = plan_over(&m, None).unwrap();
        assert_eq!(p.bytes, 32 + 3 + 8 + 2, "mod.json, LICENSE, ship.json, map.json");
        assert_eq!(p.left_out, [".git", ".hidden", "backup~", "ships/Ship_X/.DS_Store"], "hidden entries and backups are not packed");
        let top: Vec<(String, Option<usize>)> = p.top().into_iter().map(|e| (e.name, e.files)).collect();
        assert_eq!(top, [("maps".into(), Some(1)), ("ships".into(), Some(1)), ("LICENSE".into(), None), ("mod.json".into(), None)]);
        assert_eq!(size_text(p.bytes), "45 bytes");
        assert_eq!((size_text(1), size_text(2048), size_text(5 * 1_048_576)), ("1 byte".into(), "2.0 KB".into(), "5.0 MB".into()));
        assert_eq!(some_of(&["a".into(), "b".into(), "c".into()], 2), "a, b and 1 more");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folders_and_files_outside_a_mods_layout_are_warned_and_the_export_stays_possible() {
        let (root, m) = sample("layout");
        put(&m, "README.md", b"read me");
        assert!(plan_over(&m, None).unwrap().warnings.is_empty(), "a mod's own layout and a README raise nothing");
        // what a personal folder holds
        put(&m, "Photos/2024/a.jpg", b"x");
        put(&m, "Photos/b.jpg", b"x");
        put(&m, "taxes.pdf", b"x");
        let p = plan_over(&m, None).unwrap();
        assert_eq!(p.warnings.len(), 2, "{:?}", p.warnings);
        assert!(p.warnings[0].contains("Photos/ (2 files)") && p.warnings[0].contains("right folder"), "{}", p.warnings[0]);
        assert!(p.warnings[1].contains("taxes.pdf") && !p.warnings[1].contains("README"), "{}", p.warnings[1]);
        assert!(p.files.contains(&"taxes.pdf".to_string()), "a warning, not a filter: the files still go in");
        // a top folder the player's import has is part of the layout
        let import = root.join("import");
        std::fs::create_dir_all(import.join("Photos")).unwrap();
        std::fs::write(import.join("taxes.pdf"), b"x").unwrap();
        assert!(plan_over(&m, Some(&import)).unwrap().warnings.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_licence_file_that_is_only_the_editors_notice_is_not_warned() {
        use crate::project::licence::Licence;
        let (root, m) = sample("notice");
        put(&m, "LICENSE", Licence::CcBy4.notice("Gates", "Ada").as_bytes());
        assert!(plan_over(&m, None).unwrap().warnings.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_licence_is_warned_and_game_like_files_are_not_checked() {
        let (root, m) = sample("warn");
        put(&m, "models/hull.MDB", b"x");
        put(&m, "textures/a.tga", b"x");
        std::fs::remove_file(m.join("LICENSE")).unwrap();
        let w = plan_over(&m, None).unwrap().warnings;
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("LICENSE"));
        put(&m, "LICENSE.md", b"MIT");
        assert!(plan_over(&m, None).unwrap().warnings.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_without_mod_json_is_an_error_and_the_id_falls_back_to_the_folder_name() {
        let root = tree("nomod");
        let m = root.join("cool_mod");
        put(&m, "x.json", b"{}");
        assert!(plan_over(&m, None).unwrap_err().contains("mod.json"));
        put(&m, "mod.json", b"{}");
        assert_eq!(plan_over(&m, None).unwrap().id, "cool_mod");
        put(&m, "mod.json", br#"{"id": "../evil"}"#);
        assert_eq!(plan_over(&m, None).unwrap().id, "cool_mod");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_zip_has_one_top_folder_sorted_entries_and_is_reproducible() {
        let (root, m) = sample("zip");
        let p = plan_over(&m, None).unwrap();
        let (a, b) = (root.join("a.zip"), root.join("b.zip"));
        write_zip(&p, &a).unwrap();
        write_zip(&p, &b).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());

        let mut z = zip::ZipArchive::new(std::fs::File::open(&a).unwrap()).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
        assert_eq!(names, ["gates/LICENSE", "gates/maps/z/map.json", "gates/mod.json", "gates/ships/Ship_X/ship.json"]);
        let mut text = String::new();
        z.by_name("gates/mod.json").unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, std::fs::read_to_string(m.join("mod.json")).unwrap());
        let t = z.by_name("gates/LICENSE").unwrap().last_modified().unwrap();
        assert_eq!((t.year(), t.month(), t.day()), (1980, 1, 1));
        let _ = std::fs::remove_dir_all(&root);
    }
}
