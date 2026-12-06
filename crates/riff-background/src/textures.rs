use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const BACKGROUND_TEXTURE_FALLBACK: &str = "large-blobs";

static TEXTURES_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_textures_dir(dir: PathBuf) {
    if TEXTURES_DIR.set(dir).is_err() {
        log::warn!("The textures folder was already set");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundTexture {
    pub name: String,
    pub category: Option<String>,
    file: PathBuf,
}

impl BackgroundTexture {
    fn from_path(path: PathBuf) -> Option<Self> {
        let stem = path.file_stem()?.to_str()?;
        let (name, category) = match stem.rsplit_once('_') {
            Some((name, category)) if !name.is_empty() && !category.is_empty() => {
                (name.to_owned(), Some(category.to_owned()))
            }
            _ => (stem.to_owned(), None),
        };
        Some(Self {
            name,
            category,
            file: path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    fn sort_key(&self) -> (bool, &str, &str) {
        (
            self.category.is_none(),
            self.category.as_deref().unwrap_or_default(),
            &self.name,
        )
    }
}

fn textures_in(dir: &Path) -> Vec<BackgroundTexture> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut textures: Vec<BackgroundTexture> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
        .filter_map(BackgroundTexture::from_path)
        .collect();
    textures.sort_unstable_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    textures
}

pub fn background_textures() -> Vec<BackgroundTexture> {
    TEXTURES_DIR
        .get()
        .map_or_else(Vec::new, |dir| textures_in(dir))
}

pub fn background_texture(name: &str) -> Option<BackgroundTexture> {
    background_textures()
        .into_iter()
        .find(|texture| texture.name == name)
}

pub fn background_texture_label(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map_or(String::new(), |first| {
                first.to_uppercase().chain(letters).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository_dir(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    fn names_in(dir: &Path) -> Vec<String> {
        textures_in(dir)
            .into_iter()
            .map(|texture| texture.name)
            .collect()
    }

    #[test]
    fn the_folder_lists_its_textures_by_category() {
        let textures = textures_in(&repository_dir("data/hicolor/texture"));
        for name in [BACKGROUND_TEXTURE_FALLBACK, "flower-power", "snowflake"] {
            assert!(
                textures.iter().any(|found| found.name == name),
                "{} is missing",
                name
            );
        }
        assert!(textures.iter().all(|texture| texture.category.is_some()));
        assert!(textures
            .windows(2)
            .all(|pair| pair[0].sort_key() < pair[1].sort_key()));
    }

    #[test]
    fn the_category_comes_after_the_last_underscore() {
        let texture = |file: &str| BackgroundTexture::from_path(PathBuf::from(file)).unwrap();
        assert_eq!(texture("flower-power_seasonal.png").name, "flower-power");
        assert_eq!(
            texture("flower-power_seasonal.png").category.as_deref(),
            Some("seasonal")
        );
        assert_eq!(texture("clouds.png").category, None);
        assert_eq!(texture("_odd.png").name, "_odd");
        assert_eq!(texture("odd_.png").category, None);
    }

    #[test]
    fn textures_without_a_category_come_last() {
        let mut textures: Vec<BackgroundTexture> =
            ["zebra_animals.png", "apple.png", "cat_animals.png"]
                .iter()
                .filter_map(|file| BackgroundTexture::from_path(PathBuf::from(file)))
                .collect();
        textures.sort_unstable_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        let names: Vec<&str> = textures
            .iter()
            .map(|texture| texture.name.as_str())
            .collect();
        assert_eq!(names, ["cat", "zebra", "apple"]);
    }

    #[test]
    fn only_pngs_count_as_textures() {
        let dir = std::env::temp_dir().join(format!("riff-textures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["snowflake_seasonal.png", "generate-now-playing-stamps.py"] {
            std::fs::write(dir.join(file), b"").unwrap();
        }
        let names = names_in(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(names.iter().any(|name| name == "snowflake"));
        assert!(names.iter().all(|name| !name.starts_with("generate-")));
    }

    #[test]
    fn a_missing_folder_has_no_textures() {
        assert!(names_in(&repository_dir("no-such-folder")).is_empty());
    }

    #[test]
    fn labels_come_from_the_name() {
        assert_eq!(background_texture_label("flower-power"), "Flower Power");
        assert_eq!(background_texture_label("snowflake"), "Snowflake");
        assert_eq!(
            background_texture_label("aurora-horizontal"),
            "Aurora Horizontal"
        );
    }

    #[test]
    fn the_schema_default_is_the_fallback_and_it_exists() {
        let schema = include_str!("../../../data/dev.diegovsky.Riff.gschema.xml");
        let key = schema
            .find("name=\"now-playing-background-texture\"")
            .unwrap();
        let default = format!("<default>'{BACKGROUND_TEXTURE_FALLBACK}'</default>");
        let found = key + schema[key..].find("<default>").unwrap();
        assert!(schema[found..].starts_with(&default));
        assert!(names_in(&repository_dir("data/hicolor/texture"))
            .iter()
            .any(|name| name == BACKGROUND_TEXTURE_FALLBACK));
    }
}
