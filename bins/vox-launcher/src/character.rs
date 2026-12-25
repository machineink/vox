//! The character editor's fetches. The page's content policy lets it load nothing from the
//! network, so Rust fetches what the editor shows and hands it over: a portrait as a data URI, and
//! the 3D preview's files (a character's or a wardrobe item's GLB, and the three tables: head fit, bare heads, body shapes) as bytes.
//! The path comes from the page, so it is checked here: a known folder, one name of lowercase
//! letters, digits and underscores, the right extension, and a size cap for each kind. The preview's
//! files are kept in memory for the session (`Cache`), bounded in total, so turning through
//! outfits does not fetch the same 4 MB model again.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};

/// The most a character's model may be. The biggest of the catalogue's is 6.4 MB.
pub const MODEL_MAX: usize = 10 * 1024 * 1024;
/// The most a wardrobe item may be. The catalogue's are under 160 KB.
pub const ITEM_MAX: usize = 1024 * 1024;
/// The most a fit table may be. They are 7 KB and under 1 KB.
pub const TABLE_MAX: usize = 64 * 1024;
/// All the preview's files kept at once.
pub const CACHE_MAX: usize = 48 * 1024 * 1024;

/// The binary glTF magic: a model that does not start with it is not passed on.
const GLB: &[u8; 4] = b"glTF";

/// The most a portrait may be. The catalogue's are 4 to 18 KB.
pub const PORTRAIT_MAX: usize = 256 * 1024;

/// The PNG signature: a portrait that does not start with it is not passed on.
const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The site path (`/assets/portraits/<name>.png`) for a catalogue portrait, or None when `path`
/// is not exactly `portraits/<name>.png`.
pub fn portrait_url_path(path: &str) -> Option<String> {
    let name = path.strip_prefix("portraits/")?.strip_suffix(".png")?;
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    ok.then(|| format!("/assets/{path}"))
}

/// The longest name of a file in the catalogue's folders.
const NAME_MAX: usize = 64;

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// What a preview file is, from its path.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Glb,
    Json,
}

/// The folders under `props/` that hold wardrobe items (data/wardrobe.json): hats and face pieces
/// in `wardrobe`, held things in the others.
const ITEM_DIRS: [&str; 5] = ["wardrobe", "lead", "cast", "cats", "roasted"];

/// The files an outfit has under `props/outfits/<outfit>/`: one per body shape, and the hat and the
/// face piece that go with it (data/wardrobe.json).
const OUTFIT_FILES: [&str; 5] = ["standard", "wide", "peanut", "hat", "face"];

/// The site path and the size cap of a file the 3D preview may fetch: `models/<name>.glb` (a
/// character), `props/<folder>/<name>.glb` for a wardrobe item's folder,
/// `props/outfits/<outfit>/<shape>.glb` for an outfit (`<shape>` is one of `OUTFIT_FILES`), or
/// `data/head_fit.json`, `data/bare_heads.json` and `data/body_fit.json` (where hats, faces and
/// body shapes are). None for anything else.
pub fn preview_file(path: &str) -> Option<(String, usize, Kind)> {
    let glb = |rest: &str, cap| {
        let name = rest.strip_suffix(".glb")?;
        name_ok(name).then(|| (format!("/assets/{path}"), cap, Kind::Glb))
    };
    if let Some(rest) = path.strip_prefix("models/") {
        glb(rest, MODEL_MAX)
    } else if let Some(rest) = path.strip_prefix("props/outfits/") {
        let (outfit, file) = rest.split_once('/')?;
        let shape = file.strip_suffix(".glb")?;
        (name_ok(outfit) && OUTFIT_FILES.contains(&shape))
            .then(|| glb(file, ITEM_MAX))
            .flatten()
    } else if let Some(rest) = path.strip_prefix("props/") {
        let (dir, file) = rest.split_once('/')?;
        ITEM_DIRS.contains(&dir).then(|| glb(file, ITEM_MAX)).flatten()
    } else if matches!(
        path,
        "data/head_fit.json" | "data/bare_heads.json" | "data/body_fit.json"
    ) {
        Some((format!("/{path}"), TABLE_MAX, Kind::Json))
    } else {
        None
    }
}

/// Whether fetched bytes are what their path says: a GLB starts with the glTF magic, a table is
/// UTF-8 text that starts like a JSON object.
pub fn preview_bytes_ok(kind: Kind, bytes: &[u8]) -> bool {
    match kind {
        Kind::Glb => bytes.starts_with(GLB),
        Kind::Json => {
            std::str::from_utf8(bytes).is_ok_and(|t| t.trim_start().starts_with('{'))
        }
    }
}

/// Files kept by path, oldest out first when the total passes `max`. A file bigger than `max` is
/// not kept. Not shared by itself: the caller holds it behind a mutex and fetches outside the lock.
pub struct Cache {
    max: usize,
    bytes: usize,
    files: HashMap<String, Arc<Vec<u8>>>,
    order: VecDeque<String>,
}

impl Cache {
    pub fn new(max: usize) -> Cache {
        Cache { max, bytes: 0, files: HashMap::new(), order: VecDeque::new() }
    }

    pub fn get(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.files.get(key).cloned()
    }

    pub fn put(&mut self, key: &str, bytes: Arc<Vec<u8>>) {
        if bytes.len() > self.max || self.files.contains_key(key) {
            return;
        }
        self.bytes += bytes.len();
        self.files.insert(key.to_string(), bytes);
        self.order.push_back(key.to_string());
        while self.bytes > self.max {
            let Some(old) = self.order.pop_front() else { break };
            if let Some(gone) = self.files.remove(&old) {
                self.bytes -= gone.len();
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// A PNG as a `data:` URI, or None when the bytes are not a PNG.
pub fn data_uri(bytes: &[u8]) -> Option<String> {
    bytes
        .starts_with(&PNG)
        .then(|| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_portrait_of_the_catalogue_is_fetched() {
        assert_eq!(
            portrait_url_path("portraits/blue.png").as_deref(),
            Some("/assets/portraits/blue.png")
        );
        assert!(portrait_url_path("portraits/agent_bun2.png").is_some());
        for bad in [
            "",
            "portraits/.png",
            "portraits/../x.png",
            "../portraits/x.png",
            "portraits/a/b.png",
            "portraits/x.jpg",
            "portraits/X.png",
            "portraits/a b.png",
            "portraits/a.png?x=1",
            "/assets/portraits/a.png",
            "https://evil.example/portraits/a.png",
            "models/blue.png",
        ] {
            assert_eq!(portrait_url_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_previews_files_are_fetched_with_a_cap_each() {
        let ok = preview_file;
        assert_eq!(
            ok("models/cat_chef.glb"),
            Some(("/assets/models/cat_chef.glb".into(), MODEL_MAX, Kind::Glb))
        );
        assert_eq!(
            ok("props/wardrobe/top_hat.glb"),
            Some(("/assets/props/wardrobe/top_hat.glb".into(), ITEM_MAX, Kind::Glb))
        );
        assert_eq!(
            ok("data/head_fit.json"),
            Some(("/data/head_fit.json".into(), TABLE_MAX, Kind::Json))
        );
        assert!(ok("data/bare_heads.json").is_some());
        // held things live in other folders
        assert!(ok("props/lead/book.glb").is_some());
        assert!(ok("props/cats/fish.glb").is_some());
        for bad in [
            "",
            "models/.glb",
            "models/../x.glb",
            "models/a/b.glb",
            "models/x.png",
            "models/X.glb",
            "models/a.glb?x=1",
            "props/wardrobe/a/b.glb",
            "props/other/a.glb",
            "props/wardrobe/.glb",
            "props/a.glb",
            "props/../models/blue.glb",
            "data/characters.json",
            "data/../x.json",
            "data/head_fit.json/",
            "/assets/models/a.glb",
            "https://evil.example/models/a.glb",
        ] {
            assert_eq!(ok(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_outfits_files_are_fetched_per_shape_and_the_body_table_too() {
        let ok = preview_file;
        assert_eq!(
            ok("props/outfits/chef/wide.glb"),
            Some(("/assets/props/outfits/chef/wide.glb".into(), ITEM_MAX, Kind::Glb))
        );
        assert!(ok("props/outfits/chef/standard.glb").is_some());
        assert!(ok("props/outfits/chef/peanut.glb").is_some());
        assert!(ok("props/outfits/chef/hat.glb").is_some());
        assert!(ok("props/outfits/chef/face.glb").is_some());
        assert_eq!(
            ok("data/body_fit.json"),
            Some(("/data/body_fit.json".into(), TABLE_MAX, Kind::Json))
        );
        for bad in [
            "props/outfits/../x.glb",
            "props/outfits/chef/../x.glb",
            "props/outfits/chef/tall.glb",
            "props/outfits/chef/Wide.glb",
            "props/outfits/chef/wide.png",
            "props/outfits/chef.glb",
            "props/outfits/chef/a/wide.glb",
            "props/outfits//wide.glb",
            "props/outfits/Chef/wide.glb",
            "props/outfits/chef/",
        ] {
            assert_eq!(ok(bad), None, "{bad}");
        }
    }

    #[test]
    fn fetched_bytes_must_look_like_their_kind() {
        assert!(preview_bytes_ok(Kind::Glb, b"glTF\x02\0\0\0"));
        assert!(!preview_bytes_ok(Kind::Glb, b"<html>"));
        assert!(!preview_bytes_ok(Kind::Glb, b""));
        assert!(preview_bytes_ok(Kind::Json, b" {\"a\": 1}"));
        assert!(!preview_bytes_ok(Kind::Json, b"<html>"));
        assert!(!preview_bytes_ok(Kind::Json, &[0xff, 0xfe, b'{']));
    }

    #[test]
    fn the_cache_keeps_files_and_drops_the_oldest_past_its_total() {
        let mut c = Cache::new(10);
        c.put("a", Arc::new(vec![0; 4]));
        c.put("b", Arc::new(vec![0; 4]));
        assert_eq!(c.bytes(), 8);
        assert!(c.get("a").is_some());
        // 12 bytes would pass 10: the oldest goes
        c.put("c", Arc::new(vec![0; 4]));
        assert!(c.get("a").is_none());
        assert!(c.get("b").is_some() && c.get("c").is_some());
        assert_eq!(c.bytes(), 8);
        // a file bigger than the whole cache is not kept and pushes nothing out
        c.put("big", Arc::new(vec![0; 11]));
        assert!(c.get("big").is_none());
        assert_eq!(c.bytes(), 8);
        // a key already there is not counted twice
        c.put("b", Arc::new(vec![0; 4]));
        assert_eq!(c.bytes(), 8);
    }

    #[test]
    fn a_png_becomes_a_data_uri_and_nothing_else_does() {
        let mut png = PNG.to_vec();
        png.extend_from_slice(b"rest");
        let uri = data_uri(&png).unwrap();
        assert!(uri.starts_with("data:image/png;base64,iVBORw0K"));
        assert_eq!(data_uri(b"<html>"), None);
        assert_eq!(data_uri(&[]), None);
    }
}
