//! How much a device draws and keeps: one profile each for the desktop app, a browser on a
//! computer, and a phone or tablet (docs/design/chunk-streaming.md, *Budgets*), and one for a
//! desktop with cores and bandwidth to spare (`high`), which is only ever asked for by name, and
//! one for a handheld PC such as the Steam Deck (`deck`), which the desktop app picks by itself
//! when Steam says it runs on one ([`Profile::pick`]).
//!
//! The desktop picks its own; in the browser the page says which (`Start::detail`), since only
//! the page can tell a phone from a laptop. Any of the far-field numbers, and the block texture
//! size (`tex`), can be overridden
//! (`Start::far`: the desktop's `--far-<key>` flags and `VOX_FAR_<KEY>` variables, or the page),
//! and [`Detail::with_overrides`] clamps the result to what the renderer can hold. Systems read
//! the [`Detail`] resource, or the platform's default when an app doesn't insert one (the avatar
//! app).

use bevy::prelude::*;

use crate::Level;
use crate::materials::clamp_px;

/// Which kind of device this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// the desktop app: a real GPU, threads, gigabytes to spare
    Desktop,
    /// a browser on a computer: one thread, a wasm heap of a few hundred MB to be safe
    Browser,
    /// a browser on a phone or tablet: little memory, a small screen, a battery
    Mobile,
    /// the desktop app on a machine with many cores, a discrete GPU and a fast link: farther full
    /// detail and far field, bigger budgets. Never picked on its own (`--detail high`)
    High,
    /// the desktop app on a handheld PC (the Steam Deck: four Zen 2 cores and a small RDNA 2 GPU
    /// sharing about 15 W, a 1280x800 screen). Between the desktop and a browser: three rings
    /// (1 km of far field), 64 m of full detail, a smaller main-thread mesh budget and 256 px
    /// tiles, because there the frame is lost on the CPU (planning and spawning the far rings)
    /// as much as on the GPU. Picked by itself when Steam sets `SteamDeck=1`, or `--detail deck`
    Deck,
}

/// The setting names [`Detail::with_overrides`] accepts (`--far-<key>`, `VOX_FAR_<KEY>`).
pub const OVERRIDE_KEYS: [&str; 17] = ["far", "view_m", "march", "march_m", "march_steps", "footprint_px", "tree_mb", "far_depth", "far_kbps", "far_mb", "far_ambient", "tex", "water", "haze", "clouds", "cloud_shadows", "foliage"];

/// The highest water level (`Detail::water`): 2 is full, 1 lite, 0 flat. Above it the water shader
/// has no row of its table (docs/design/water.md section 9).
pub const WATER_MAX: u8 = 2;

/// The highest foliage level (`Detail::foliage`): 3 high, 2 full, 1 lite, 0 minimal. Above it the
/// foliage table (`foliage::Lods::for_level`) has no row.
pub const FOLIAGE_MAX: u8 = 3;

/// The highest cloud level (`Detail::clouds`): 0 flat, 1 lite, 2 full, 3 high (`sky.wesl`'s
/// `cloud_deck`, docs/design/clouds.md).
pub const CLOUDS_MAX: u8 = 3;

impl Profile {
    /// A profile by name (`desktop`, `browser`, `mobile`), as the page sends it.
    pub fn parse(name: &str) -> Option<Profile> {
        match name.trim().to_ascii_lowercase().as_str() {
            "desktop" => Some(Profile::Desktop),
            "browser" => Some(Profile::Browser),
            "mobile" => Some(Profile::Mobile),
            "high" => Some(Profile::High),
            "deck" => Some(Profile::Deck),
            _ => None,
        }
    }

    /// What this build runs as when nobody says: the desktop app natively, a computer's
    /// browser in wasm.
    pub fn native() -> Profile {
        if cfg!(target_arch = "wasm32") { Profile::Browser } else { Profile::Desktop }
    }

    /// The profile a start runs with: the one named (`--detail`, the settings file, the page),
    /// else the Deck's when Steam says this is a Steam Deck (`SteamDeck=1`), else
    /// [`Profile::native`]. A name that is not a profile counts as none.
    pub fn pick(named: Option<&str>, steam_deck: Option<&str>) -> Profile {
        named.and_then(Profile::parse).unwrap_or_else(|| {
            if !cfg!(target_arch = "wasm32") && is_steam_deck(steam_deck) { Profile::Deck } else { Profile::native() }
        })
    }

    /// How many agents are animated at once, the nearest to the camera first; the rest hold their
    /// pose (`vox-world::agents`). Each animated character costs the CPU a pose a frame, and the
    /// Deck's four cores are the frame's limit there, so a village of NPCs must not take them.
    pub fn animated_agents(self) -> usize {
        match self {
            Profile::Desktop | Profile::High => 64,
            Profile::Deck | Profile::Browser => 16,
            Profile::Mobile => 8,
        }
    }

    /// How far full detail reaches from above, metres: what the screen shows of the ground at the
    /// farthest zoom (audit 5.8: phone 32, browser and Deck 48, desktop 64, `high` 96).
    pub fn topdown_view_m(self) -> f32 {
        match self {
            Profile::Mobile => 32.0,
            Profile::Browser | Profile::Deck => 48.0,
            Profile::Desktop => 64.0,
            Profile::High => 96.0,
        }
    }

    pub fn detail(self) -> Detail {
        match self {
            Profile::Desktop => Detail {
                profile: self,
                view_m: 128.0,
                // four rings: the far field reaches 2 km (128 m x 2^4); a world grants four by default
                lod_rings: 4,
                echo_m: 64.0,
                mesh_budget_ms: 8,
                far_start_max: u32::MAX,
                far_show_max: u32::MAX,
                replan_frames: 0,
                // off until the march beats the rings on the target GPUs (docs/design/far-bench-2026-11-28.md)
                far: true,
                march: false,
                march_m: 1024.0,
                march_steps: 160,
                footprint_px: 1.0,
                tree_mb: 64,
                far_depth: 9,
                // 4000 kbps: the far field's share. The view asks for four times this (receive.rs),
                // 16 Mb/s, for chunks and far tiles together. Raised from 2000 so the chunks ahead of a
                // fast flight arrive sooner (docs/design/load-performance.md, what is still slow)
                far_kbps: 4000,
                far_mb: 64,
                far_ambient: 0.5,
                texture_px: 512,
                water: 2,
                haze: false,
                clouds: 2,
                cloud_shadows: true,
                volumetric_fog: true,
                depth_of_field: true,
                anti_alias: AntiAlias::Msaa,
                anisotropy: 8,
                foliage: 2,
            },
            // measured on a Ryzen 7 9800X3D and an RTX 5080 (docs/design/load-performance.md): the
            // meshing runs on the async compute threads, so the frame's share stays small; 192 m of
            // full detail is 3.4 times the chunks of 128 m, and the march reaches 1.5 km (the rings 3 km,
            // 192 m x 2^4). A world grants at most its own radius (vox-server's `--view-radius`, 128 m
            // by default, so 2 km of rings)
            Profile::High => Detail {
                profile: self,
                view_m: 192.0,
                lod_rings: 4,
                echo_m: 64.0,
                mesh_budget_ms: 6,
                far_start_max: u32::MAX,
                far_show_max: u32::MAX,
                replan_frames: 0,
                far: true,
                march: false,
                march_m: 1536.0,
                march_steps: 160,
                footprint_px: 1.0,
                tree_mb: 96,
                far_depth: 9,
                far_kbps: 8000,
                far_mb: 256,
                far_ambient: 0.5,
                texture_px: 512,
                water: 2,
                haze: false,
                clouds: 3,
                cloud_shadows: true,
                volumetric_fog: true,
                depth_of_field: true,
                anti_alias: AntiAlias::Msaa,
                anisotropy: 8,
                foliage: 3,
            },
            // a Steam Deck in orbit ran 10 to 20 fps on the desktop profile, with the GPU at 17 ms
            // and frames of over half a second: the far rings' planning and spawning on four slow
            // cores. One ring fewer is a quarter of the ring chunks (the outer ring is the biggest),
            // and 96 m of full detail is under half the chunks of 128 m. Then a capture on the deck profile
            // (GPU timed, Low level, the yard) read 4.4 ms of GPU a frame and 64 m of full detail took
            // it to 3.0 (96 m: 4.3; the clouds' level or the water's: under 0.3 ms each): the blocks'
            // and rings' fill is what a GPU a quarter the size cannot spare, so 64 m, as a browser has
            Profile::Deck => Detail {
                profile: self,
                view_m: 64.0,
                lod_rings: 3,
                echo_m: 48.0,
                mesh_budget_ms: 4,
                far_start_max: 4,
                far_show_max: 4,
                replan_frames: 15,
                far: true,
                march: false,
                march_m: 512.0,
                march_steps: 96,
                footprint_px: 1.5,
                tree_mb: 32,
                far_depth: 8,
                far_kbps: 2000,
                // the Deck has 16 GB and the client used about 800 MB there: keep the desktop's far
                // tile cache, so tiles flown past are not fetched and meshed again
                far_mb: 64,
                far_ambient: 0.5,
                texture_px: 256,
                water: 1,
                haze: false,
                clouds: 1,
                cloud_shadows: false,
                volumetric_fog: true,
                depth_of_field: true,
                anti_alias: AntiAlias::Off,
                anisotropy: 4,
                foliage: 1,
            },
            Profile::Browser => Detail {
                profile: self,
                view_m: 64.0,
                lod_rings: 3,
                echo_m: 48.0,
                mesh_budget_ms: 5,
                far_start_max: u32::MAX,
                far_show_max: u32::MAX,
                replan_frames: 0,
                far: true,
                march: false,
                march_m: 512.0,
                march_steps: 96,
                footprint_px: 1.5,
                tree_mb: 16,
                far_depth: 8,
                // 2000 kbps: the view asks for four times this (receive.rs), 8 Mb/s for chunks and
                // far tiles together. 768 (3 Mb/s) left a city's dense chunks arriving for seconds
                // after a crossing; the server paces it, and a slower link only queues
                far_kbps: 2000,
                // room for the tiles that faster budget brings
                far_mb: 32,
                far_ambient: 0.5,
                texture_px: 256,
                water: 1,
                haze: false,
                clouds: 1,
                cloud_shadows: false,
                volumetric_fog: true,
                depth_of_field: false,
                anti_alias: AntiAlias::Fxaa,
                anisotropy: 4,
                foliage: 1,
            },
            Profile::Mobile => Detail {
                profile: self,
                view_m: 32.0,
                lod_rings: 2,
                echo_m: 24.0,
                mesh_budget_ms: 3,
                far_start_max: u32::MAX,
                far_show_max: u32::MAX,
                replan_frames: 0,
                far: true,
                march: false,
                march_m: 0.0,
                march_steps: 0,
                footprint_px: 2.0,
                tree_mb: 0,
                far_depth: 6,
                far_kbps: 384,
                far_mb: 8,
                far_ambient: 0.5,
                texture_px: 128,
                water: 0,
                haze: false,
                clouds: 0,
                cloud_shadows: false,
                volumetric_fog: true,
                depth_of_field: false,
                anti_alias: AntiAlias::Fxaa,
                anisotropy: 2,
                foliage: 0,
            },
        }
    }
}

/// The numbers a profile gives. Distances are metres, so they hold at any block size.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    pub profile: Profile,
    /// full detail out to this far: what streaming will ask for (chunk-streaming.md §3, §4)
    pub view_m: f32,
    /// coarser rings past it, each twice as far and twice as coarse (§5)
    pub lod_rings: u8,
    /// a portal's echo holds the destination this far round its arrival point
    pub echo_m: f32,
    /// meshing may take this long each frame (at least one chunk always goes)
    pub mesh_budget_ms: u32,
    /// most far-ring meshing jobs started in a frame (`u32::MAX`: no cap). The Deck's far-ring
    /// backlog stayed near 8,000 and its main thread paid for every start and every hand-over, so
    /// there the work is spread over frames; a frame that does little drains the backlog slower but
    /// never at the cost of the frame
    pub far_start_max: u32,
    /// most finished far rings put on screen in a frame (`u32::MAX`: no cap)
    pub far_show_max: u32,
    /// fewest frames between two replans of the far rings, which re-mark every ring over a changed
    /// tile as stale (0: replan as soon as something changed)
    pub replan_frames: u32,
    /// far-field tiles are kept and drawn as mesh rings
    pub far: bool,
    /// the ray-march pass draws the far field
    pub march: bool,
    /// farthest the ray-march reaches, metres. `with_overrides` zeroes it while the march is off;
    /// the raw browser table keeps its reach so that `march=1` has one
    pub march_m: f32,
    /// most steps per ray (the shader's own cap is 512; this one is 256)
    pub march_steps: u32,
    /// a march node stops being refined when smaller than this many pixels
    pub footprint_px: f32,
    /// the ray-march tree buffer cap, MB (kept under WebGPU's default 128 MiB binding)
    pub tree_mb: u32,
    /// finest far-octree depth the client asks for and meshes (9 = 0.5 m cells, 6 = 4 m)
    pub far_depth: u8,
    /// far tile budget, kilobits per second (the server paces it)
    pub far_kbps: u32,
    /// memory the client keeps for far tiles, MB
    pub far_mb: u32,
    /// multiplies the march's ambient light (the scene's `GlobalAmbientLight`), so far shading
    /// can be tuned against the near meshes; 1 is the scene's own ambient light
    /// scales the march's ambient light; 0.5 by default (set against the sea at noon with the flat
    /// ambient, before the sky/ground split: re-check it with `tools/dev/far_bench.sh` screenshots)
    pub far_ambient: f32,
    /// the texture size the block packs are read at, in pixels (128, 256, 512 or 1024). Desktop
    /// 512, browser 256, phone 128. Section 5 of block-catalogue.md says a browser without a
    /// compressed format takes 128; the profile cannot see the format (`materials::pick_format`
    /// does), so that step is not made here.
    pub texture_px: u32,
    /// how much of the water the shader draws: 2 full (waves, scroll, foam, streaks, the window
    /// from below), 1 lite (three waves, no gusts, no second ripple, no crest streaks), 0 flat
    /// (depth colour, shore foam, two waves, no swell in the vertex shader, no window). Desktop 2,
    /// browser 1, phone 0.
    /// Section 9 of water.md is the table; the level reaches the shader in `water_numbers.w`.
    pub water: u8,
    /// the old haze over the planet's ground: fog that thickens from the camera out. Off (the
    /// default) the air is clear and the fog only closes in over the far field's last stretch,
    /// to hide where it ends (`outdoors::earth_falloff`). Weather, biomes and water still thin
    /// the view either way.
    pub haze: bool,
    /// how much of the clouds the sky shader marches (`sky.wesl`'s `cloud_deck`): 3 high (32 steps,
    /// 4 light taps), 2 full (22, 3), 1 lite (12 steps, 2 taps, one octave of billows), 0 flat (one
    /// layer of noise, no march). Desktop 2, `high` 3, the Deck and a browser 1, a phone 0
    /// (docs/design/clouds.md).
    pub clouds: u8,
    /// the clouds' shadows drift over the world's blocks (`block.wesl`). On for the desktop and
    /// `high`, off elsewhere: one more layer of noise for every block pixel
    pub cloud_shadows: bool,
    /// the camera may draw the fog volume (still only at the `High` level, and only where the
    /// weather is foggy: `outdoors::weather_look`). Off from above: a top-down pixel is far from
    /// the fog's box, and the pass costs the frame what it cannot show there
    pub volumetric_fog: bool,
    /// the camera may keep its near-plane defocus (`vox-client`'s `near_focus`). Off from above,
    /// where it softens the character under the cursor for nothing
    pub depth_of_field: bool,
    /// how the world camera smooths edges. A multisampled target costs every pass its samples,
    /// which a browser, a phone or an integrated GPU pays for in per-pixel work (audit 2026-12-19
    /// item 9: about 14 of High's 18 ms extra at 1080p on the 890M were post and MSAA); a voxel
    /// image has few long diagonals, so FXAA after the resolve is enough there. The far march needs a multisampled camera (`far_march`), so on the FXAA rows `march=1` draws no march.
    pub anti_alias: AntiAlias,
    /// the block texture arrays' anisotropic filtering, 1 to 16 (8 on the desktop and `high`, 4 in
    /// a browser and on the Deck, 2 on a phone): fewer taps for the ground at grazing angles
    pub anisotropy: u16,
    /// how much foliage the client draws and how far (`foliage::Lods::for_level`): 3 high (trees
    /// in full to 24 m, block-size to 56 m, leaf cards to 128 m), 2 full (18, 44, 96), 1 lite
    /// (10, 26, 72: the Deck's, where the GPU's fill is what the frame lacks), 0 minimal (6, 16,
    /// 40, no sway, a phone). The sway in the vertex shader is on from 1 up
    pub foliage: u8,
}

/// How a camera smooths edges: a preset's choice ([`Detail::anti_alias`]), and what
/// [`crate::aa::Aa::resolve`] settles on for the world camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntiAlias {
    /// Bevy's 4x multisampling
    Msaa,
    /// no multisampling and FXAA over the finished image
    Fxaa,
    /// no multisampling and SMAA over the finished image (only ever asked for by `--aa smaa`)
    Smaa,
    /// none
    Off,
}

impl AntiAlias {
    /// What a draw level leaves of it: `Low` draws without multisampling (the Deck's reason was
    /// its small GPU, the browser's the same), while FXAA is one cheap pass and stays.
    pub fn at(self, level: Level) -> AntiAlias {
        if self == AntiAlias::Msaa && level == Level::Low { AntiAlias::Off } else { self }
    }
}

impl Default for Detail {
    fn default() -> Self {
        Profile::native().detail()
    }
}

impl Detail {
    /// The resource if the app has one, else the platform's default.
    pub fn of(d: Option<&Detail>) -> Detail {
        d.copied().unwrap_or_default()
    }

    /// The rows for the camera (docs/design/audit-2026-12-19-engine-rendering.md, 5.8).
    /// `from_above` is the view from above ([`crate::client::WorldClient::topdown_view`]): there
    /// the far rings are off, full detail reaches only as far as the screen does, and volumetric
    /// fog and depth of field are off: the rings' 10,000 entities and shadow casters cost the
    /// frame more than a view of the ground near you can use. The radius only ever shrinks, so a
    /// smaller `view_m` the player set is kept. Any other camera gets the profile's own rows.
    pub fn for_camera(self, from_above: bool) -> Detail {
        if !from_above {
            return self;
        }
        Detail {
            view_m: self.view_m.min(self.profile.topdown_view_m()),
            lod_rings: 0,
            volumetric_fog: false,
            depth_of_field: false,
            ..self
        }
    }

    /// This profile's numbers with `key=value` overrides applied, in order (a later pair wins).
    /// Keys are [`OVERRIDE_KEYS`]; bools take 1, 0, true, false, on or off. A pair that is not
    /// `key=value`, an unknown key or an unparsable value is returned as a problem and left
    /// out; the rest still apply. The result is clamped to what the renderer can hold.
    pub fn with_overrides(self, pairs: &[String]) -> (Detail, Vec<String>) {
        let mut d = self;
        let mut problems = Vec::new();
        // march=1 said outright: the one way a phone gets the march
        let mut explicit_march = false;
        for pair in pairs {
            let Some((key, value)) = pair.split_once('=') else {
                problems.push(format!("detail override {pair:?} is not key=value; ignored"));
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            let set = match key.as_str() {
                "far" => flag(value).map(|v| d.far = v),
                "view_m" => float(value).map(|v| d.view_m = v),
                "march" => flag(value).map(|v| {
                    d.march = v;
                    explicit_march = v;
                }),
                "march_m" => float(value).map(|v| d.march_m = v),
                "march_steps" => whole(value).map(|v| d.march_steps = v),
                "footprint_px" => float(value).map(|v| d.footprint_px = v),
                "tree_mb" => whole(value).map(|v| d.tree_mb = v),
                "far_depth" => whole(value).map(|v| d.far_depth = v),
                "far_kbps" => whole(value).map(|v| d.far_kbps = v),
                "far_mb" => whole(value).map(|v| d.far_mb = v),
                "far_ambient" => float(value).map(|v| d.far_ambient = v),
                "water" => whole(value).map(|v| d.water = v),
                "haze" => flag(value).map(|v| d.haze = v),
                "clouds" => whole(value).map(|v| d.clouds = v),
                "cloud_shadows" => flag(value).map(|v| d.cloud_shadows = v),
                "foliage" => whole(value).map(|v| d.foliage = v),
                // clamped to a size a pack comes in, so a bad value never reaches the loader
                "tex" => whole(value).map(|v| d.texture_px = clamp_px(v)),
                _ => {
                    problems.push(format!("detail override {pair:?}: no setting called {key:?}; ignored"));
                    continue;
                }
            };
            if let Err(why) = set {
                problems.push(format!("detail override {pair:?}: {why}; ignored"));
            }
        }
        (d.clamp(explicit_march), problems)
    }

    /// Keep every number inside what the renderer and the memory budget can hold, and turn the
    /// march off wherever it has nothing to draw with.
    fn clamp(mut self, explicit_march: bool) -> Detail {
        // a NaN or infinity gets the profile's own value, never spreads into the renderer
        let base = self.profile.detail();
        if !self.march_m.is_finite() {
            self.march_m = base.march_m;
        }
        if !self.footprint_px.is_finite() {
            self.footprint_px = base.footprint_px;
        }
        // full detail out to 16 m at least (a phone's floor) and no further than 256 m, the
        // streaming radius the server and the mesh rings are sized for
        if !self.view_m.is_finite() {
            self.view_m = base.view_m;
        }
        self.view_m = self.view_m.clamp(16.0, 256.0);
        // the server only has far tiles out to full detail times 2^rings: farther is empty air
        let supplied = self.view_m * (1u32 << self.lod_rings.min(8)) as f32;
        self.march_m = self.march_m.clamp(0.0, 8192.0).min(supplied);
        self.march_steps = self.march_steps.min(256);
        self.footprint_px = self.footprint_px.clamp(0.25, 8.0);
        // WebGPU's default binding is 128 MiB; stay well under it
        self.tree_mb = self.tree_mb.min(96);
        self.far_depth = self.far_depth.clamp(1, 9);
        self.far_kbps = self.far_kbps.clamp(16, 8000);
        self.far_mb = self.far_mb.clamp(1, 256);
        // a NaN or infinity gets the profile's own value, as the other floats do
        self.far_ambient = if self.far_ambient.is_finite() { self.far_ambient.clamp(0.0, 4.0) } else { base.far_ambient };
        // a phone marches only when asked for by name
        if self.profile == Profile::Mobile && !explicit_march {
            self.march = false;
        }
        if !self.far || self.tree_mb == 0 || self.march_m == 0.0 || self.march_steps == 0 {
            self.march = false;
        }
        if !self.march {
            self.march_m = 0.0;
        }
        // the shader's table has three rows; a bigger level has no row and would draw as full
        self.water = self.water.min(WATER_MAX);
        // likewise the clouds' table: a bigger level would march like the highest
        self.clouds = self.clouds.min(CLOUDS_MAX);
        // likewise the foliage table: a bigger level has no row
        self.foliage = self.foliage.min(FOLIAGE_MAX);
        self
    }
}

/// Whether Steam says this is a Steam Deck: it sets `SteamDeck=1` there (also in desktop mode when
/// started from Steam). The same test as `hud::deck_like`'s, without the window size: a small
/// window on a desktop is not a slow machine.
pub fn is_steam_deck(env_steam_deck: Option<&str>) -> bool {
    env_steam_deck.map(str::trim) == Some("1")
}

/// The draw level a start runs at and whether auto quality is on, from `--quality` (`low`,
/// `medium`, `high`, `auto`; `None` or empty when not given). Unset, the desktop app draws at
/// High, a browser at Medium, and the Deck's profile at Medium with auto quality on, so it can
/// still drop to Low (no shadows, HDR, bloom or multisampling) when Medium is too much. A value
/// that is not one of those is returned as a problem, with the default.
pub fn start_level(quality: Option<&str>, profile: Profile) -> (Level, bool, Option<String>) {
    let (default, auto) = match profile {
        Profile::Deck => (Level::Medium, true),
        _ if cfg!(target_arch = "wasm32") => (Level::Medium, false),
        _ => (Level::High, false),
    };
    let q = quality.map(|q| q.trim().to_ascii_lowercase());
    match q.as_deref() {
        None | Some("") => (default, auto, None),
        Some("auto") => (default, true, None),
        Some(q) => match Level::parse(q) {
            Some(l) => (l, false, None),
            None => (default, auto, Some(format!("{q:?} is not low, medium, high or auto; using the default"))),
        },
    }
}

/// Sets the anisotropic filtering of a texture array's sampler to `clamp` ([`Detail::anisotropy`]).
/// The arrays are decoded with 8x (`materials::decode_array`) because the file does not know the
/// device; a clamp over 1 needs the linear filters they already have.
pub fn set_anisotropy(image: &mut Image, clamp: u16) {
    if let bevy::image::ImageSampler::Descriptor(d) = &mut image.sampler {
        d.anisotropy_clamp = clamp.clamp(1, 16);
    }
}

/// Whether an adapter draws on the CPU (a software rasteriser: llvmpipe, SwiftShader, WARP). Named by
/// its adapter name, the way the browser and the desktop both report it.
pub fn is_software_adapter(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["llvmpipe", "softpipe", "lavapipe", "swiftshader", "software", "basic render", "warp"].iter().any(|s| n.contains(s))
}

/// The highest draw level an adapter holds at its default: `Low` for a software rasteriser (it
/// cannot run shadows or the post stack at a usable rate), else `High`. Only a default: a level
/// the player named is kept.
pub fn adapter_cap(name: &str) -> Level {
    if is_software_adapter(name) { Level::Low } else { Level::High }
}

/// A bool setting: 1, 0, true, false, on or off (any case).
fn flag(value: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "on" => Ok(true),
        "0" | "false" | "off" => Ok(false),
        _ => Err(format!("expected 1, 0, true, false, on or off, got {value:?}")),
    }
}

/// A whole-number setting.
fn whole<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value.parse().map_err(|_| format!("expected a whole number, got {value:?}"))
}

/// A metres or pixels setting: a finite number.
fn float(value: &str) -> Result<f32, String> {
    match value.parse::<f32>() {
        Ok(x) if x.is_finite() => Ok(x),
        _ => Err(format!("expected a finite number, got {value:?}")),
    }
}

/// Auto quality: no step is made before this many seconds, so the first frames (shader
/// compiles, asset loads) do not count against the device.
pub const AUTO_SETTLE_S: f32 = 12.0;
/// Auto quality judges the frame rate over windows this long; the caller counts the frames.
pub const AUTO_WINDOW_S: f32 = 5.0;
/// Auto quality steps down when a window's frame rate is below this.
pub const AUTO_MIN_FPS: f32 = 45.0;

/// The level one step down when the frame rate can't keep up, or `None` to stay. `fps` is the
/// rate over the last window and `elapsed_s` the time since start. Nothing steps before
/// [`AUTO_SETTLE_S`], nothing steps at [`AUTO_MIN_FPS`] or more, and `Low` stays. The test is
/// written as one `due` so that a NaN rate or time stays put, as it did inline.
pub fn auto_level(level: Level, fps: f32, elapsed_s: f32) -> Option<Level> {
    let due = elapsed_s > AUTO_SETTLE_S && fps < AUTO_MIN_FPS;
    match level {
        Level::High if due => Some(Level::Medium),
        Level::Medium if due => Some(Level::Low),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_level_steps_down_once_when_slow_after_settling() {
        // High at 30 fps after 20 s goes to Medium; Medium goes to Low; Low stays
        assert_eq!(auto_level(Level::High, 30.0, 20.0), Some(Level::Medium));
        assert_eq!(auto_level(Level::Medium, 30.0, 20.0), Some(Level::Low));
        assert_eq!(auto_level(Level::Low, 30.0, 20.0), None);
        // still settling: 30 fps at 5 s does nothing
        assert_eq!(auto_level(Level::High, 30.0, 5.0), None);
        // fast enough: 60 fps does nothing
        assert_eq!(auto_level(Level::High, 60.0, 20.0), None);
        // exactly at the settle time and the threshold, nothing steps (strict, as before)
        assert_eq!(auto_level(Level::High, 30.0, AUTO_SETTLE_S), None);
        assert_eq!(auto_level(Level::High, AUTO_MIN_FPS, 20.0), None);
        // a NaN rate or time never steps
        assert_eq!(auto_level(Level::High, f32::NAN, 20.0), None);
        assert_eq!(auto_level(Level::High, 30.0, f32::NAN), None);
    }

    #[test]
    fn a_steam_deck_picks_the_deck_profile_unless_one_is_named() {
        assert_eq!(Profile::pick(None, Some("1")), if cfg!(target_arch = "wasm32") { Profile::native() } else { Profile::Deck });
        assert_eq!(Profile::pick(None, None), Profile::native());
        assert_eq!(Profile::pick(None, Some("0")), Profile::native());
        assert_eq!(Profile::pick(Some("desktop"), Some("1")), Profile::Desktop, "a name wins");
        assert_eq!(Profile::pick(Some("toaster"), Some("1")), Profile::pick(None, Some("1")), "a bad name is none");
        let (k, problems) = Profile::Deck.detail().with_overrides(&[]);
        assert!(problems.is_empty());
        assert_eq!((k.view_m, k.lod_rings, k.texture_px), (64.0, 3, 256), "inside the clamps");
    }

    #[test]
    fn the_deck_starts_at_medium_with_auto_quality() {
        assert_eq!(start_level(None, Profile::Deck), (Level::Medium, true, None));
        assert_eq!(start_level(Some(" "), Profile::Deck), (Level::Medium, true, None));
        assert_eq!(start_level(Some("high"), Profile::Deck), (Level::High, false, None), "a level said outright stays");
        assert!(start_level(Some("Auto"), Profile::Desktop).1);
        let (l, auto, problem) = start_level(Some("ultra"), Profile::Deck);
        assert_eq!((l, auto), (Level::Medium, true));
        assert!(problem.is_some());
        if !cfg!(target_arch = "wasm32") {
            assert_eq!(start_level(None, Profile::Desktop), (Level::High, false, None));
        }
    }

    fn ov(pairs: &[&str]) -> Vec<String> {
        pairs.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn profiles_by_name_and_smaller_on_smaller_devices() {
        assert_eq!(Profile::parse(" Mobile "), Some(Profile::Mobile));
        assert_eq!(Profile::parse("browser"), Some(Profile::Browser));
        assert_eq!(Profile::parse("toaster"), None);
        assert_eq!(Profile::parse("HIGH"), Some(Profile::High));
        assert_eq!(Profile::parse("deck"), Some(Profile::Deck));
        let [h, d, k, b, m] = [Profile::High, Profile::Desktop, Profile::Deck, Profile::Browser, Profile::Mobile].map(Profile::detail);
        // (the high profile's main-thread budget is smaller: its meshing is on other threads)
        assert!(h.view_m > d.view_m && h.far_kbps > d.far_kbps && h.far_mb > d.far_mb && h.march_m > d.march_m);
        for (big, small) in [(h, d), (d, k), (k, b), (b, m)] {
            assert!(big.view_m >= small.view_m && big.echo_m >= small.echo_m);
            // (the Deck's is smaller than a browser's: a browser meshes on its one thread, the
            // Deck on others, and it is the Deck's main thread that is short)
            assert!(big.mesh_budget_ms >= small.mesh_budget_ms || matches!(big.profile, Profile::High | Profile::Deck));
            assert!(big.lod_rings >= small.lod_rings);
            assert!(big.march_m >= small.march_m && big.march_steps >= small.march_steps);
            assert!(big.tree_mb >= small.tree_mb && big.far_depth >= small.far_depth);
            assert!(big.far_kbps >= small.far_kbps && big.far_mb >= small.far_mb);
        }
        assert_eq!(Detail::default().profile, Profile::native());
        assert_ne!(Profile::native(), Profile::High, "only ever asked for by name");
        let (h, problems) = Profile::High.detail().with_overrides(&[]);
        assert!(problems.is_empty());
        assert_eq!(h.view_m, 192.0, "inside the clamps");
        assert_eq!(h.far_kbps, 8000);
        assert_eq!(h.far_mb, 256);
        assert_eq!(Detail::default(), Profile::native().detail());
    }

    #[test]
    fn far_field_table_per_profile() {
        let d = Profile::Desktop.detail();
        assert!(d.far && !d.march, "the rings are the default until the march measures better");
        assert_eq!(d.march_m, 1024.0);
        assert_eq!(d.march_steps, 160);
        assert_eq!(d.footprint_px, 1.0);
        assert_eq!(d.tree_mb, 64);
        assert_eq!(d.far_depth, 9);
        assert_eq!(d.far_kbps, 4000);
        assert_eq!(d.far_mb, 64);

        let b = Profile::Browser.detail();
        assert!(b.far && !b.march);
        assert_eq!(b.march_m, 512.0);
        assert_eq!(b.march_steps, 96);
        assert_eq!(b.footprint_px, 1.5);
        assert_eq!(b.tree_mb, 16);
        assert_eq!(b.far_depth, 8);
        assert_eq!(b.far_kbps, 2000);
        assert_eq!(b.far_mb, 32);

        let m = Profile::Mobile.detail();
        assert!(m.far && !m.march);
        assert_eq!(m.march_m, 0.0);
        assert_eq!(m.march_steps, 0);
        assert_eq!(m.footprint_px, 2.0);
        assert_eq!(m.tree_mb, 0);
        assert_eq!(m.far_depth, 6);
        assert_eq!(m.far_kbps, 384);
        assert_eq!(m.far_mb, 8);
    }

    #[test]
    fn for_camera_from_above_has_no_rings_and_a_smaller_view() {
        for p in [Profile::Desktop, Profile::High, Profile::Deck, Profile::Browser, Profile::Mobile] {
            let d = p.detail();
            let top = d.for_camera(true);
            assert_eq!(top.lod_rings, 0, "{p:?}");
            assert!(!top.volumetric_fog && !top.depth_of_field, "{p:?}");
            assert_eq!(top.view_m, d.view_m.min(p.topdown_view_m()), "{p:?}");
            assert!(top.view_m <= d.view_m, "{p:?}");
            // the rest is the profile's own
            assert_eq!(Detail { view_m: d.view_m, lod_rings: d.lod_rings, volumetric_fog: d.volumetric_fog, depth_of_field: d.depth_of_field, ..top }, d, "{p:?}");
        }
        assert_eq!(Profile::Desktop.detail().for_camera(true).view_m, 64.0);
        assert_eq!(Profile::High.detail().for_camera(true).view_m, 96.0);
    }

    #[test]
    fn the_post_stack_follows_the_tier() {
        // multisampling only where the GPU is big; FXAA in the browser and on a phone; the Deck none
        assert_eq!(Profile::Desktop.detail().anti_alias, AntiAlias::Msaa);
        assert_eq!(Profile::High.detail().anti_alias, AntiAlias::Msaa);
        assert_eq!(Profile::Deck.detail().anti_alias, AntiAlias::Off);
        assert_eq!(Profile::Browser.detail().anti_alias, AntiAlias::Fxaa);
        assert_eq!(Profile::Mobile.detail().anti_alias, AntiAlias::Fxaa);
        // the browser keeps Medium (shadows, bloom, grade) but not the defocus
        assert!(!Profile::Browser.detail().depth_of_field && !Profile::Mobile.detail().depth_of_field);
        assert!(Profile::Desktop.detail().depth_of_field);
        // anisotropy falls with the tier and stays in the range the sampler takes
        let a = |p: Profile| p.detail().anisotropy;
        assert!(a(Profile::High) >= a(Profile::Deck) && a(Profile::Deck) >= a(Profile::Mobile));
        for p in [Profile::Desktop, Profile::High, Profile::Deck, Profile::Browser, Profile::Mobile] {
            assert!((1..=16).contains(&a(p)), "{p:?}");
        }
    }

    #[test]
    fn anisotropy_is_set_and_stays_in_range() {
        use bevy::image::{ImageSampler, ImageSamplerDescriptor};
        let mut img = Image { sampler: ImageSampler::Descriptor(ImageSamplerDescriptor::linear()), ..Image::default() };
        set_anisotropy(&mut img, 2);
        let ImageSampler::Descriptor(d) = &img.sampler else { panic!("a descriptor sampler") };
        assert_eq!(d.anisotropy_clamp, 2);
        set_anisotropy(&mut img, 0);
        let ImageSampler::Descriptor(d) = &img.sampler else { panic!("a descriptor sampler") };
        assert_eq!(d.anisotropy_clamp, 1, "never below 1");
    }

    #[test]
    fn low_drops_multisampling_but_keeps_fxaa() {
        assert_eq!(AntiAlias::Msaa.at(Level::Low), AntiAlias::Off);
        assert_eq!(AntiAlias::Msaa.at(Level::Medium), AntiAlias::Msaa);
        assert_eq!(AntiAlias::Fxaa.at(Level::Low), AntiAlias::Fxaa);
        assert_eq!(AntiAlias::Off.at(Level::High), AntiAlias::Off);
    }

    #[test]
    fn a_software_adapter_is_capped_at_low() {
        for n in ["llvmpipe (LLVM 17.0.6, 256 bits)", "SwiftShader Device (Subzero)", "Microsoft Basic Render Driver", "Microsoft Direct3D12 (WARP)", "lavapipe"] {
            assert_eq!(adapter_cap(n), Level::Low, "{n}");
        }
        for n in ["NVIDIA GeForce RTX 4070", "AMD Radeon 890M Graphics (RADV GFX1150)", "Apple M2", "Intel(R) Arc(tm) Graphics", ""] {
            assert_eq!(adapter_cap(n), Level::High, "{n}");
        }
    }

    #[test]
    fn for_camera_leaves_the_other_views_alone() {
        for p in [Profile::Desktop, Profile::High, Profile::Deck, Profile::Browser, Profile::Mobile] {
            assert_eq!(p.detail().for_camera(false), p.detail(), "{p:?}");
        }
    }

    #[test]
    fn for_camera_keeps_a_view_the_player_made_smaller() {
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["view_m=40"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.for_camera(true).view_m, 40.0);
    }

    #[test]
    fn overrides_apply() {
        let (d, problems) = Profile::Browser.detail().with_overrides(&ov(&["march=1", "march_m=300", "far_depth=7"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(d.march);
        assert_eq!(d.march_m, 300.0);
        assert_eq!(d.far_depth, 7);
        assert_eq!(d.march_steps, 96, "untouched keys keep the profile's value");
    }

    #[test]
    fn the_settings_crate_names_the_same_details_and_far_keys() {
        assert_eq!(vox_settings::FAR_KEYS, OVERRIDE_KEYS);
        for name in vox_settings::DETAILS {
            assert!(Profile::parse(name).is_some(), "{name}");
        }
        for name in ["desktop", "browser", "mobile", "high", "deck"] {
            assert!(vox_settings::DETAILS.contains(&name), "{name}");
        }
    }

    #[test]
    fn every_key_is_known_and_bools_take_words() {
        for key in OVERRIDE_KEYS {
            let (_, problems) = Profile::Desktop.detail().with_overrides(&[format!("{key}=0")]);
            assert!(problems.is_empty(), "{key}: {problems:?}");
        }
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["far=OFF"]));
        assert!(problems.is_empty());
        assert!(!d.far);
        let (d, _) = Profile::Browser.detail().with_overrides(&ov(&["march=on"]));
        assert!(d.march);
        // clear air by default; haze=on brings the old haze back
        assert!(!Profile::Desktop.detail().haze);
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["haze=on"]));
        assert!(problems.is_empty() && d.haze);
    }

    #[test]
    fn unknown_and_bad_values_are_reported_and_ignored() {
        let base = Profile::Desktop.detail();
        let (d, problems) = base.with_overrides(&ov(&[
            "bogus=1",
            "far_depth=lots",
            "march=maybe",
            "tree_mb",
            "footprint_px=NaN",
            "far_mb=-4",
        ]));
        assert_eq!(problems.len(), 6, "{problems:?}");
        assert_eq!(d, base.with_overrides(&[]).0, "nothing bad was applied (march_m is zeroed while the march is off)");
    }

    #[test]
    fn values_are_clamped() {
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["march=1", "march_steps=9999", "tree_mb=500", "far_depth=0"]));
        assert_eq!(d.march_steps, 256);
        assert_eq!(d.tree_mb, 96);
        assert_eq!(d.far_depth, 1);

        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["march=1", "footprint_px=100", "march_m=1e9", "far_kbps=1", "far_mb=9999"]));
        assert_eq!(d.footprint_px, 8.0);
        assert_eq!(d.march_m, 2048.0, "held to what the rings can supply: 128 m x 2^4");
        assert_eq!(d.far_kbps, 16);
        assert_eq!(d.far_mb, 256);

        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["footprint_px=NaN"]));
        assert_eq!(problems.len(), 1);
        assert_eq!(d.footprint_px, Profile::Desktop.detail().footprint_px);
    }

    #[test]
    fn march_off_without_far_or_tree_or_reach() {
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["far=0", "march=1"]));
        assert!(!d.far && !d.march);
        assert_eq!(d.march_m, 0.0);

        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["tree_mb=0"]));
        assert!(!d.march);

        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["march_m=0"]));
        assert!(!d.march);
    }

    #[test]
    fn mobile_marches_only_when_asked_for_by_name() {
        let (d, _) = Profile::Mobile.detail().with_overrides(&[]);
        assert!(!d.march);

        // no reach and no tree on a phone: nothing to march with
        let (d, _) = Profile::Mobile.detail().with_overrides(&ov(&["march=1"]));
        assert!(!d.march);

        let (d, problems) = Profile::Mobile.detail().with_overrides(&ov(&["march=1", "march_m=100", "tree_mb=16"]));
        assert!(problems.is_empty());
        // (still no steps: a march that cannot step draws nothing, so it stays off)
        assert!(!d.march);
        let (d, problems) = Profile::Mobile.detail().with_overrides(&ov(&["march=1", "march_m=100", "tree_mb=16", "march_steps=64"]));
        assert!(problems.is_empty());
        assert!(d.march);
        assert_eq!(d.march_m, 100.0);
    }

    #[test]
    fn far_ambient_defaults_to_half_and_is_a_known_key() {
        assert!(OVERRIDE_KEYS.contains(&"far_ambient"));
        for profile in [Profile::Desktop, Profile::Browser, Profile::Mobile] {
            assert_eq!(profile.detail().far_ambient, 0.5, "{profile:?}");
        }
    }

    #[test]
    fn far_ambient_override_parses_clamps_and_rejects_nan() {
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["far_ambient=0.5"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.far_ambient, 0.5);

        let (d, _) = Profile::Browser.detail().with_overrides(&ov(&["far_ambient=9"]));
        assert_eq!(d.far_ambient, 4.0);
        let (d, _) = Profile::Browser.detail().with_overrides(&ov(&["far_ambient=-2"]));
        assert_eq!(d.far_ambient, 0.0);

        let (d, problems) = Profile::Mobile.detail().with_overrides(&ov(&["far_ambient=NaN"]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(d.far_ambient, 0.5, "a NaN is ignored, so the profile's value stays");
    }

    #[test]
    fn only_the_deck_spreads_the_far_rings_over_frames() {
        let k = Profile::Deck.detail();
        assert!(k.far_start_max <= 8 && k.far_show_max <= 8 && k.replan_frames >= 10, "the Deck's far work is capped a frame");
        for p in [Profile::High, Profile::Desktop, Profile::Browser, Profile::Mobile] {
            let d = p.detail();
            assert_eq!((d.far_start_max, d.far_show_max, d.replan_frames), (u32::MAX, u32::MAX, 0), "{p:?} is as it was");
        }
    }

    #[test]
    fn view_m_override_parses_clamps_and_rejects_nan() {
        assert!(OVERRIDE_KEYS.contains(&"view_m"));
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["view_m=64"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.view_m, 64.0);

        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["view_m=4"]));
        assert_eq!(d.view_m, 16.0);
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["view_m=1e9"]));
        assert_eq!(d.view_m, 256.0);

        let (d, problems) = Profile::Browser.detail().with_overrides(&ov(&["view_m=NaN"]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(d.view_m, Profile::Browser.detail().view_m, "a NaN is ignored, so the profile's value stays");
    }

    #[test]
    fn override_pairs_without_equals_are_reported() {
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["far"]));
        assert_eq!(problems.len(), 1);
        assert_eq!(d, Profile::Desktop.detail().with_overrides(&[]).0);
    }

    #[test]
    fn texture_size_default_per_profile() {
        assert_eq!(Profile::Desktop.detail().texture_px, 512);
        assert_eq!(Profile::Browser.detail().texture_px, 256);
        assert_eq!(Profile::Mobile.detail().texture_px, 128);
    }

    #[test]
    fn tex_override_clamps_to_a_pack_size() {
        assert!(OVERRIDE_KEYS.contains(&"tex"));
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["tex=1024"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.texture_px, 1024);
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["tex=700"]));
        assert_eq!(d.texture_px, 512);
        let (d, _) = Profile::Browser.detail().with_overrides(&ov(&["tex=50"]));
        assert_eq!(d.texture_px, 128);
        let (d, _) = Profile::Mobile.detail().with_overrides(&ov(&["tex=9999"]));
        assert_eq!(d.texture_px, 1024);
        let (d, problems) = Profile::Mobile.detail().with_overrides(&ov(&["tex=big"]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(d.texture_px, 128, "a value that does not parse is ignored");
    }

    #[test]
    fn water_level_per_profile_and_override() {
        assert!(OVERRIDE_KEYS.contains(&"water"));
        assert_eq!(Profile::Desktop.detail().water, 2);
        assert_eq!(Profile::Browser.detail().water, 1);
        assert_eq!(Profile::Mobile.detail().water, 0);

        let (d, problems) = Profile::Mobile.detail().with_overrides(&ov(&["water=2"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.water, 2);
        // a level above the table's top is held to it, not drawn as something it is not
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["water=9"]));
        assert_eq!(d.water, WATER_MAX);
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["water=lots"]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(d.water, 2, "a value that does not parse is ignored");
    }

    #[test]
    fn foliage_level_per_profile_and_override() {
        assert!(OVERRIDE_KEYS.contains(&"foliage"));
        // the Deck draws lighter foliage than the desktop, a phone the lightest, `high` the most
        assert_eq!(Profile::Deck.detail().foliage, 1);
        assert_eq!(Profile::Desktop.detail().foliage, 2);
        assert_eq!(Profile::High.detail().foliage, 3);
        assert_eq!(Profile::Mobile.detail().foliage, 0);
        assert!(Profile::Deck.detail().foliage < Profile::Desktop.detail().foliage);

        let (d, problems) = Profile::Deck.detail().with_overrides(&ov(&["foliage=2"]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.foliage, 2);
        // a level above the table's top is held to it
        let (d, _) = Profile::Desktop.detail().with_overrides(&ov(&["foliage=9"]));
        assert_eq!(d.foliage, FOLIAGE_MAX);
        let (d, problems) = Profile::Desktop.detail().with_overrides(&ov(&["foliage=lots"]));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(d.foliage, 2, "a value that does not parse is ignored");
    }
}
