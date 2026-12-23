use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub type PlaylistOrderByUser = HashMap<String, Vec<String>>;

pub fn default_layout_path() -> PathBuf {
    gio::glib::user_data_dir()
        .join("riff")
        .join("sidebar-layout.json")
}

pub fn load_order_map(path: &Path) -> PlaylistOrderByUser {
    let contents = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(e) => {
            error!("Failed to read sidebar layout from {}: {e}", path.display());
            return HashMap::new();
        }
    };
    if contents.trim().is_empty() {
        return HashMap::new();
    }
    serde_json::from_str(&contents).unwrap_or_else(|e| {
        error!(
            "Failed to parse sidebar layout from {}: {e}",
            path.display()
        );
        HashMap::new()
    })
}

pub fn save_order_map(path: &Path, map: &PlaylistOrderByUser) -> bool {
    let json = match serde_json::to_string_pretty(map) {
        Ok(j) => j,
        Err(e) => {
            error!("Failed to serialize sidebar layout: {e}");
            return false;
        }
    };
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            error!(
                "Failed to create directory {} for sidebar layout: {e}",
                parent.display()
            );
            return false;
        }
    }
    let tmp_path = path.with_extension("json.tmp");
    if let Err(e) = fs::write(&tmp_path, json) {
        error!(
            "Failed to write temporary sidebar layout {}: {e}",
            tmp_path.display()
        );
        return false;
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        error!(
            "Failed to move temporary sidebar layout into {}: {e}",
            path.display()
        );
        let _ = fs::remove_file(&tmp_path);
        return false;
    }
    true
}

pub fn get_playlist_order(user_id: &str) -> Vec<String> {
    get_playlist_order_at(&default_layout_path(), user_id)
}

pub fn get_playlist_order_at(path: &Path, user_id: &str) -> Vec<String> {
    load_order_map(path).remove(user_id).unwrap_or_default()
}

/// Order `items` according to `saved_order`, appending any unseen items in their original order.
pub fn apply_order<T, F>(items: Vec<T>, saved_order: &[String], id_of: F) -> Vec<T>
where
    F: Fn(&T) -> &str,
{
    if saved_order.is_empty() {
        return items;
    }
    let mut by_id: HashMap<String, T> = HashMap::with_capacity(items.len());
    let mut fallback_order: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        let id = id_of(&item).to_string();
        fallback_order.push(id.clone());
        by_id.insert(id, item);
    }

    let mut ordered = Vec::with_capacity(by_id.len());
    for id in saved_order {
        if let Some(item) = by_id.remove(id) {
            ordered.push(item);
        }
    }
    for id in fallback_order {
        if let Some(item) = by_id.remove(&id) {
            ordered.push(item);
        }
    }
    ordered
}

fn seed_missing(order: &mut Vec<String>, visible_ids: &[String]) {
    let mut existing: HashSet<String> = order.iter().cloned().collect();
    for id in visible_ids {
        if existing.insert(id.clone()) {
            order.push(id.clone());
        }
    }
}

pub fn move_playlist(
    user_id: &str,
    dragged_id: &str,
    target_id: &str,
    insert_after: bool,
    visible_ids: &[String],
) -> bool {
    move_playlist_at(
        &default_layout_path(),
        user_id,
        dragged_id,
        target_id,
        insert_after,
        visible_ids,
    )
}

pub fn move_playlist_at(
    path: &Path,
    user_id: &str,
    dragged_id: &str,
    target_id: &str,
    insert_after: bool,
    visible_ids: &[String],
) -> bool {
    if dragged_id == target_id {
        return false;
    }
    let mut map = load_order_map(path);
    let order = map.entry(user_id.to_string()).or_default();
    seed_missing(order, visible_ids);

    let Some(from_idx) = order.iter().position(|id| id == dragged_id) else {
        return false;
    };
    if !order.iter().any(|id| id == target_id) {
        return false;
    }

    let moved = order.remove(from_idx);
    let Some(target_idx) = order.iter().position(|id| id == target_id) else {
        return false;
    };
    let insert_idx = target_idx + usize::from(insert_after);
    order.insert(insert_idx, moved);

    save_order_map(path, &map)
}

pub fn move_playlist_step(user_id: &str, id: &str, delta: isize, visible_ids: &[String]) -> bool {
    move_playlist_step_at(&default_layout_path(), user_id, id, delta, visible_ids)
}

pub fn move_playlist_step_at(
    path: &Path,
    user_id: &str,
    id: &str,
    delta: isize,
    visible_ids: &[String],
) -> bool {
    let Some(idx) = visible_ids.iter().position(|x| x == id) else {
        return false;
    };
    let target_idx = idx as isize + delta;
    if target_idx < 0 || target_idx >= visible_ids.len() as isize {
        return false;
    }
    move_playlist_at(
        path,
        user_id,
        id,
        &visible_ids[target_idx as usize],
        delta > 0,
        visible_ids,
    )
}

pub fn prune_order(user_id: &str, valid_playlist_ids: &[String]) -> bool {
    prune_order_at(&default_layout_path(), user_id, valid_playlist_ids)
}

pub fn prune_order_at(path: &Path, user_id: &str, valid_playlist_ids: &[String]) -> bool {
    let mut map = load_order_map(path);
    let Some(order) = map.get_mut(user_id) else {
        return false;
    };
    let valid: HashSet<&str> = valid_playlist_ids.iter().map(String::as_str).collect();
    let len_before = order.len();
    order.retain(|id| valid.contains(id.as_str()));
    if order.len() == len_before {
        return false;
    }
    if order.is_empty() {
        map.remove(user_id);
    }
    save_order_map(path, &map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "riff-sidebar-layout-test-{name}-{}.json",
            std::process::id()
        ))
    }

    #[test]
    fn malformed_json_returns_empty_map() {
        let path = temp_path("malformed");
        fs::write(&path, "{not valid json").unwrap();
        assert!(load_order_map(&path).is_empty());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn move_playlist_seeds_and_reorders() {
        let path = temp_path("move");
        let _ = fs::remove_file(&path);
        let visible = vec!["p1".into(), "p2".into(), "p3".into()];

        assert!(move_playlist_at(&path, "u1", "p3", "p1", false, &visible));
        assert_eq!(get_playlist_order_at(&path, "u1"), vec!["p3", "p1", "p2"]);

        assert!(move_playlist_at(&path, "u1", "p3", "p2", true, &visible));
        assert_eq!(get_playlist_order_at(&path, "u1"), vec!["p1", "p2", "p3"]);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn step_move_respects_bounds() {
        let path = temp_path("step");
        let _ = fs::remove_file(&path);
        let visible = vec!["a".into(), "b".into(), "c".into()];

        assert!(!move_playlist_step_at(&path, "u1", "a", -1, &visible));
        assert!(!move_playlist_step_at(&path, "u1", "c", 1, &visible));
        assert!(move_playlist_step_at(&path, "u1", "a", 1, &visible));
        assert_eq!(get_playlist_order_at(&path, "u1"), vec!["b", "a", "c"]);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn apply_order_appends_new_playlists() {
        let saved = vec!["p2".to_string(), "p1".to_string()];
        let ordered = apply_order(
            vec!["p1".to_string(), "p2".to_string(), "p3".to_string()],
            &saved,
            |s| s.as_str(),
        );
        assert_eq!(ordered, vec!["p2", "p1", "p3"]);
    }

    #[test]
    fn prune_removes_deleted_playlists() {
        let path = temp_path("prune");
        let _ = fs::remove_file(&path);
        let visible = vec!["p1".into(), "p2".into(), "p3".into()];
        assert!(move_playlist_at(&path, "u1", "p3", "p1", false, &visible));
        assert!(prune_order_at(&path, "u1", &["p1".into(), "p3".into()]));
        assert_eq!(get_playlist_order_at(&path, "u1"), vec!["p3", "p1"]);

        let _ = fs::remove_file(&path);
    }
}
