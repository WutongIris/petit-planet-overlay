use std::path::{Path, PathBuf};

fn push_unique_candidate(candidates: &mut Vec<PathBuf>, p: PathBuf) {
    if !candidates.iter().any(|existing| existing == &p) {
        candidates.push(p);
    }
}

pub const REQUIRED_INDEX_FILES: &[&str] = &[
    "search_index.json",
    "recipes.json",
    "npc_gifts.json",
    "icon_index.bin",
];

pub fn hot_update_data_dir() -> PathBuf {
    crate::hotkey::app_data_dir().join("data")
}

pub fn has_complete_data_set(dir: &Path) -> bool {
    REQUIRED_INDEX_FILES.iter().all(|name| {
        let p = dir.join(name);
        p.is_file() && std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false)
    })
}

/// Locate the lightweight lookup data directory containing `search_index.json`.
/// Hot-updated `%LOCALAPPDATA%\PetitPlanetWiki\data` is preferred only when complete.
pub fn find_matcher_data_dir() -> Option<PathBuf> {
    let hot_dir = hot_update_data_dir();
    if has_complete_data_set(&hot_dir) {
        return Some(hot_dir);
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push_unique_candidate(&mut candidates, dir.join("data"));
            push_unique_candidate(&mut candidates, dir.to_path_buf());
            let mut cur = dir.to_path_buf();
            for _ in 0..6 {
                push_unique_candidate(&mut candidates, cur.join("data"));
                push_unique_candidate(&mut candidates, cur.join("app").join("data"));
                if let Some(p) = cur.parent() {
                    cur = p.to_path_buf();
                } else {
                    break;
                }
            }
        }
    }
    push_unique_candidate(&mut candidates, hot_dir);
    if let Ok(cwd) = std::env::current_dir() {
        let mut cur = cwd;
        for _ in 0..5 {
            push_unique_candidate(&mut candidates, cur.join("data"));
            push_unique_candidate(&mut candidates, cur.join("app").join("data"));
            if let Some(p) = cur.parent() {
                cur = p.to_path_buf();
            } else {
                break;
            }
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(app_dir) = manifest.parent() {
        push_unique_candidate(&mut candidates, app_dir.join("data"));
    }

    candidates
        .into_iter()
        .find(|cand| cand.join("search_index.json").is_file())
}
