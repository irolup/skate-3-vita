//! Cross-movie imports for the HUD movies (doc 42, "Tutorial callout"): a HUD movie that imports menu library movies
//! (hudtutorial: source/controls/gesture_item, button_item2) links them from the exported menu movie set, the way the
//! menu stage does (apt_movie `link_imports`). Imported shapes are copied into the HUD's shape map with their texture
//! paths made relative to the HUD folder.
use crate::fe::apt_imports::{library_key, resolve, MovieDecl};
use crate::fe::apt_movie::{Actions, Character, Movie};
use crate::fe::apt_scene::Shapes;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Where the menu movie set sits next to `private/hud` (texture paths in it are relative to that folder).
const MENU_FROM_HUD: &str = "../menu-movies";

/// A HUD movie's import table. tools/prepare_hud.py writes its `exports` as bare character ids (no linkage names), so
/// they are left out: nothing imports from a HUD movie.
fn hud_decl(json: &serde_json::Value) -> Result<MovieDecl, String> {
    // skate_vita (memory): the exports alone, not the movie's whole tree.
    let exports = json.get("exports").and_then(|e| e.as_array()).map(|e| e.iter().filter(|e| e.is_object()).cloned().collect());
    MovieDecl::with_exports(json, exports.map(serde_json::Value::Array).as_ref())
}

/// skate_vita (memory): a movie's file with its large parts read into their own types at once. As one JSON tree a 0.6 MB
/// movie took 10 MB for a moment, and each challenge loads up to eight: in University that burst found the heap full.
pub struct MovieFile {
    /// The file's object without `actions` and `shapes`, its characters without their frames.
    pub rest: serde_json::Value,
    pub characters: Vec<Character>,
    pub actions: Actions,
    pub shapes: Shapes,
}

impl MovieFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Parts {
            characters: Vec<Character>,
            actions: Actions,
            shapes: Shapes,
        }
        let Parts { characters, actions, shapes } = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let rest = serde_json::Value::Object(slim(bytes, &["actions", "shapes"])?);
        Ok(Self { rest, characters, actions, shapes })
    }
}

/// A file's object without the fields `skip`, and without the frames of its characters: skipped while reading.
pub(crate) fn slim(bytes: &[u8], skip: &[&str]) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    struct Object<'a> {
        skip: &'a [&'a str],
        /// The fields `skip` names here; `characters` holds objects with fields of their own to skip.
        top: bool,
    }
    struct Characters;
    impl<'de> DeserializeSeed<'de> for Characters {
        type Value = Vec<serde_json::Value>;
        fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_seq(self)
        }
    }
    impl<'de> Visitor<'de> for Characters {
        type Value = Vec<serde_json::Value>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list of characters")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(c) = seq.next_element_seed(Object { skip: &["frames"], top: false })? {
                out.push(serde_json::Value::Object(c));
            }
            Ok(out)
        }
    }
    impl<'de> DeserializeSeed<'de> for Object<'_> {
        type Value = serde_json::Map<String, serde_json::Value>;
        fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_map(self)
        }
    }
    impl<'de> Visitor<'de> for Object<'_> {
        type Value = serde_json::Map<String, serde_json::Value>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = serde_json::Map::new();
            while let Some(key) = map.next_key::<String>()? {
                if self.skip.contains(&key.as_str()) {
                    map.next_value::<IgnoredAny>()?;
                } else if self.top && key == "characters" {
                    out.insert(key, serde_json::Value::Array(map.next_value_seed(Characters)?));
                } else {
                    out.insert(key, map.next_value()?);
                }
            }
            Ok(out)
        }
    }
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let out = Object { skip, top: true }.deserialize(&mut d).map_err(|e| e.to_string())?;
    d.end().map_err(|e| e.to_string())?;
    Ok(out)
}

#[derive(Clone, Default)]
pub struct HudLibraries {
    decls: BTreeMap<String, MovieDecl>,
    movies: BTreeMap<String, Movie>,
    shapes: BTreeMap<String, Shapes>,
    /// Libraries that did not load, with the reason.
    pub failures: Vec<String>,
    /// Each library's root init actions (class definitions, registerClass), libraries a library imports first: retail
    /// loads every imported library before linking (sub_82E7E8C0) and they run then.
    pub init: Vec<Vec<crate::fe::apt_vm::Instruction>>,
}

impl HudLibraries {
    /// Loads every library the given HUD movies import, transitively, from `<menu_root>/movies/<key>.json`. A library
    /// that is missing or does not load stays absent (its import is left empty, like retail's null slot).
    pub fn load(menu_root: &Path, sources: &[&serde_json::Value]) -> Self {
        Self::load_with(&|path: &str| std::fs::read(menu_root.join(path)).map_err(|e| format!("{path}: {e}")), sources)
    }

    /// skate_vita (Phase 5 C11): [`Self::load`] with the menu set read through `read` (the Vita's comes from ui.pak).
    /// The shared language table is left out: the HUD movie brings its own.
    pub fn load_with(read: &dyn Fn(&str) -> Result<Vec<u8>, String>, sources: &[&serde_json::Value]) -> Self {
        let mut libs = Self::default();
        // The language table, fonts and native font data every menu movie shares (retail_menu_movies `merged`).
        let mut queue: Vec<String> = sources.iter().filter_map(|s| hud_decl(s).ok()).flat_map(|d| d.imports.into_iter().map(|i| library_key(&i.file))).collect();
        // A movie without imports reads nothing.
        let mut shared = serde_json::Map::new();
        if !queue.is_empty() {
            // skate_vita (memory): 1 MB of the file's 1.3 is the language table, skipped as it is read.
            shared = read("shared.json").ok().and_then(|b| slim(&b, &["language"]).ok()).unwrap_or_default();
            shared.insert("language".into(), serde_json::Value::Object(Default::default()));
        }
        // The fonts built once: with the JSON merged into every library each had its own copy (8 MB for the tutorial's).
        let fields: Vec<String> = shared.keys().cloned().collect();
        let shared = serde_json::Value::Object(shared);
        let shared_text = if queue.is_empty() { None } else { crate::fe::apt_text::SharedText::from_json(&shared).ok() };
        while let Some(key) = queue.pop() {
            if libs.decls.contains_key(&key) || libs.decls.len() >= crate::fe::apt_imports::MAX_MOVIES {
                continue;
            }
            let loaded = (|| -> Result<_, String> {
                let bytes = read(&format!("movies/{key}.json"))?;
                let file = MovieFile::parse(&bytes)?;
                drop(bytes);
                let json = file.rest;
                let text = match &shared_text {
                    Some(text) if fields.iter().all(|f| json.get(f).is_none()) => crate::fe::apt_text::TextAssets::with_shared(&json, text)?,
                    // A library with fonts of its own.
                    _ => {
                        let merged = crate::fe::retail_menu_movies::merged(json.clone(), shared.as_object().unwrap_or(&Default::default()));
                        crate::fe::apt_text::TextAssets::load(&merged)?
                    }
                };
                Ok((MovieDecl::from_json(&json)?, Movie::from_parts(&json, file.characters, file.actions, text)?, file.shapes))
            })();
            let (decl, movie, shapes) = match loaded {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("HUD import library {key} does not load: {e}");
                    libs.failures.push(format!("{key}: {e}"));
                    continue;
                }
            };
            queue.extend(decl.imports.iter().map(|i| library_key(&i.file)));
            let root_init: Vec<_> = movie.characters.get(&0).into_iter().flat_map(|c| &c.frames).flat_map(|f| &f.controls)
                .filter(|c| c.type_name == "do_init_action").filter_map(|c| movie.actions.get(&c.actions_offset.to_string()).cloned()).collect();
            libs.init.splice(0..0, root_init);
            libs.decls.insert(key.clone(), decl);
            libs.movies.insert(key.clone(), movie);
            libs.shapes.insert(key, shapes);
        }
        libs
    }

    pub fn is_empty(&self) -> bool {
        self.movies.is_empty()
    }

    /// The HUD movie with its imports linked.
    pub fn link(&self, key: &str, json: &serde_json::Value) -> Result<Movie, String> {
        let mut movie = Movie::load(json)?;
        self.link_into(key, json, &mut movie)?;
        Ok(movie)
    }

    /// Links the imports `json` declares into its loaded `movie`.
    pub fn link_into(&self, key: &str, json: &serde_json::Value, movie: &mut Movie) -> Result<(), String> {
        if self.is_empty() {
            return Ok(());
        }
        let decl = hud_decl(json)?;
        let resolution = resolve(key, decl, &mut self.decls.clone());
        movie.link_imports(key, &resolution, &self.movies)?;
        Ok(())
    }

    /// The shapes `movie` copied in, keyed by their ids in it, textures re-rooted at the HUD folder.
    pub fn imported_shapes(&self, movie: &Movie) -> Shapes {
        let mut out = Shapes::new();
        for (local, (key, id)) in &movie.shape_origins {
            let Some(shapes) = self.shapes.get(key).and_then(|s| s.get(id)) else { continue };
            let mut shapes = shapes.clone();
            for t in shapes.iter_mut().filter_map(|s| s.texture.as_mut()) {
                t.rgba = format!("{MENU_FROM_HUD}/{}", t.rgba);
            }
            out.insert(*local, shapes);
        }
        out
    }
}
