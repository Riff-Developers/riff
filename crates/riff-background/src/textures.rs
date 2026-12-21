use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static TEXTURES_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_textures_dir(dir: PathBuf) {
    if TEXTURES_DIR.set(dir).is_err() {
        log::warn!("The textures folder was already set");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundTexture {
    pub name: String,
    file: PathBuf,
}

impl BackgroundTexture {
    fn from_path(path: PathBuf) -> Option<Self> {
        let name = path.file_stem()?.to_str()?.to_owned();
        Some(Self { name, file: path })
    }

    pub fn path(&self) -> &Path {
        &self.file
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
    textures.sort_unstable_by(|a, b| a.name.cmp(&b.name));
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
    fn the_folder_lists_its_textures_by_name() {
        let textures = textures_in(&repository_dir("data/hicolor/texture"));
        for name in ["blob-medium", "snowflake"] {
            assert!(
                textures.iter().any(|found| found.name == name),
                "{} is missing",
                name
            );
        }
        assert!(textures.windows(2).all(|pair| pair[0].name < pair[1].name));
    }

    #[test]
    fn only_pngs_count_as_textures() {
        let dir = std::env::temp_dir().join(format!("riff-textures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["snowflake.png", "generate-now-playing-stamps.py"] {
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
        assert_eq!(background_texture_label("blob-large"), "Blob Large");
        assert_eq!(background_texture_label("snowflake"), "Snowflake");
        assert_eq!(
            background_texture_label("aurora-horizontal"),
            "Aurora Horizontal"
        );
    }

    #[test]
    fn the_schema_default_exists() {
        let schema = include_str!("../../../data/dev.diegovsky.Riff.gschema.xml");
        let key = schema
            .find("name=\"now-playing-background-texture\"")
            .unwrap();
        let start = key + schema[key..].find("<default>'").unwrap() + "<default>'".len();
        let default = &schema[start..start + schema[start..].find('\'').unwrap()];
        assert!(names_in(&repository_dir("data/hicolor/texture"))
            .iter()
            .any(|name| name == default));
    }
}
