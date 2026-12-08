//! vox-client: play Vox. Your character walks into a world: the Void first, and through
//! its doorways to others.
//!
//! The same app runs on the desktop (`vox-client --token <launch code>`) and in the browser
//! (built for WebAssembly by `tools/dev/build_web.sh`, started by the directory's play page). The
//! world itself (blocks, sky, weather, portals, other players, walking and building) is
//! vox-world's; this crate brings the window, the camera, the light, and your character with
//! what you chose to wear.

use std::time::Duration;

use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    core_pipeline::tonemapping::Tonemapping,
    gltf::Gltf,
    post_process::bloom::Bloom,
    prelude::*,
    camera::{Exposure, Hdr},
    render::view::ColorGrading,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use serde::Deserialize;
use vox_world::{
    KeyLight, Level, LocalAvatar, WorldCamera, WorldRender, blocks, client as world, materials, outdoors, portals, pose,
};
use vox_world::wardrobe::{DEFAULT_FIT, Fit, Slot, hat_top, load_bare, load_fits, placement};

/// The studio intro: the one the desktop game plays at its start (`intro::ink_drop`), and the lab
/// its candidates were made in, each an example (docs/design/studio-intro.md).
#[cfg(not(target_arch = "wasm32"))]
pub mod intro;
/// The session's performance record (vox-hdn.8): each second's frame and link numbers, and events.
pub mod perf;
/// The F3 performance overlay: the last second's numbers, shown as text under the frame rate.
pub mod overlay;
/// The display settings from `settings.toml` (window mode, frame limit, brightness), applied at start.
pub mod display;

/// The witness script (docs/design/witness.md section 5): its parser (text to steps, no engine) and
/// the runner that takes the steps through the game (`witness_app`).
#[cfg(not(target_arch = "wasm32"))]
pub mod witness;

/// Resource packs for Bevy's asset server: a file a pack replaces (`vox_world::files::overlay_path`)
/// is read from the pack, anything else from the assets folder as usual.
#[cfg(not(target_arch = "wasm32"))]
mod overlay_reader {
    use std::path::Path;

    use bevy::asset::io::{AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader, VecReader, file::FileAssetReader};

    pub struct PackReader {
        base: FileAssetReader,
    }

    impl PackReader {
        /// The asset source for the default (unnamed) source, over the assets folder `assets`.
        pub fn source(assets: String) -> (AssetSourceId<'static>, AssetSourceBuilder) {
            let builder = AssetSourceBuilder::new(move || Box::new(PackReader { base: FileAssetReader::new(&assets) }));
            (AssetSourceId::Default, builder)
        }
    }

    impl AssetReader for PackReader {
        async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
            let packed = path.to_str().and_then(|p| vox_world::files::overlay_path(&p.replace('\\', "/"))).and_then(|o| std::fs::read(o).ok());
            Ok(match packed {
                Some(bytes) => Box::new(VecReader::new(bytes)) as Box<dyn Reader + 'a>,
                None => Box::new(self.base.read(path).await?) as Box<dyn Reader + 'a>,
            })
        }

        // packs hold no .meta files: the base's apply (and AssetMetaCheck::Never asks for none)
        async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
            self.base.read_meta(path).await
        }

        async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
            self.base.read_directory(path).await
        }

        async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
            self.base.is_directory(path).await
        }
    }
}

/// How to start: which world, who you are and what you look like.
#[derive(Deserialize, Clone, Debug, Default, Resource)]
pub struct Start {
    /// the world server (`ws://host:7780/ws`)
    pub url: String,
    /// a sign-in token from the directory
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub name: String,
    /// your character's model, under the assets folder
    #[serde(default)]
    pub model: String,
    /// what you wear, by wardrobe item id
    #[serde(default)]
    pub wear: Vec<String>,
    /// the page's canvas (browser only)
    #[serde(default)]
    pub canvas: Option<String>,
    /// watch the world instead of playing: no sign-in, no avatar, no controls or HUD, a
    /// drifting camera (the front page's live view)
    #[serde(default)]
    pub watch: bool,
    /// edit the world (the in-world editor, for those the world lets change it): the page
    /// sends commands and hears events through `editor_command` and `window.vox_editor`.
    /// Browser only: the desktop client ignores it, since there is no page to talk to
    #[serde(default)]
    pub edit: bool,
    /// how much this device draws and keeps: `desktop`, `browser` or `mobile`
    /// (vox_world::detail). The page says which in the browser; unknown or missing means the
    /// platform's default.
    #[serde(default)]
    pub detail: Option<String>,
    /// the draw level: `low`, `medium`, `high` or `auto`. `auto` starts at the platform's level and
    /// steps down while the frame rate stays low (`auto_quality`); unset means the platform's level
    #[serde(default)]
    pub quality: Option<String>,
    /// overrides of the far-field numbers, each `key=value` (keys and rules in
    /// vox_world::detail). The desktop fills them from `--far-<key>` flags and `VOX_FAR_<KEY>`
    /// environment variables; the page may send them too. Bad pairs are logged and ignored.
    #[serde(default)]
    pub far: Vec<String>,
    /// play the studio intro first (`intro::ink_drop`, desktop only): the desktop sets it unless
    /// `--no-intro` (or `VOX_NO_INTRO`) or `--watch`; the browser never plays it
    #[serde(default)]
    pub intro: bool,
    /// draw the characters bevelled (`vox_world::bevel`): the desktop sets it from `--bevel on`;
    /// off by default, and the browser leaves it off
    #[serde(default)]
    pub bevel: bool,
    /// the directory (`https://vox.fail`), where the signed publisher list is read
    /// (signed-packs.md section 5). The desktop sets it from `--directory`; the browser leaves it
    /// out and uses the page's own origin, which is the directory
    #[serde(default)]
    pub directory: Option<String>,
    /// the display settings (`settings.toml`'s `[display]`): window mode, frame limit, brightness
    /// (`display.rs`). The desktop reads them from the player's folder; the browser keeps the
    /// defaults, so it is not in the page's JSON
    #[serde(skip)]
    pub display: vox_settings::Display,
}

impl Start {
    /// Fill in what a token says (name, character) where nothing else did.
    pub fn from_token(mut self) -> Start {
        if let Some(c) = self.token.as_deref().and_then(vox_core::auth::peek) {
            if self.name.is_empty() {
                self.name = c.name;
            }
            if self.model.is_empty() {
                self.model = c.character.model;
                self.wear = c.character.wear;
            }
        }
        if self.model.is_empty() {
            self.model = "models/reporter.glb".into();
        }
        self
    }
}

/// Steam's markers in the environment (`SteamDeck=1` on the Deck), read once at start.
#[derive(Resource, Default)]
struct SteamEnv {
    deck: Option<String>,
    os: Option<String>,
}

/// Deck-sized screens get a larger HUD and menus ([`vox_world::hud::ui_scale_for`]). This follows
/// the window, so a resize (or a screenshot at another size) changes it. Only written on change,
/// so the UI is not marked changed every frame.
fn fit_ui_scale(steam: Res<SteamEnv>, mut scale: ResMut<bevy::ui::UiScale>, windows: Query<&Window, With<bevy::window::PrimaryWindow>>) {
    let Ok(window) = windows.single() else { return };
    let size = (window.width().round() as u32, window.height().round() as u32);
    let deck = vox_world::hud::deck_like(steam.deck.as_deref(), steam.os.as_deref(), size);
    let want = vox_world::hud::ui_scale_for(deck, window.height());
    if scale.0 != want {
        scale.0 = want;
    }
}

/// Your character, and its clips.
#[derive(Resource, Default)]
struct Me {
    graph: Option<Handle<AnimationGraph>>,
    idle: Option<AnimationNodeIndex>,
    walk: Option<AnimationNodeIndex>,
    /// every clip of the character, by name, in its animation graph (the emotes play these)
    clips: std::collections::HashMap<String, AnimationNodeIndex>,
    /// the emote playing, if one is
    emoting: Option<AnimationNodeIndex>,
    player: Option<Entity>,
    walking: bool,
    gltf: Option<Handle<Gltf>>,
    spawned: bool,
    dressed: bool,
}

/// The app, ready to run.
pub fn app(start: Start, assets: String) -> App {
    // taken before `start` moves into the app
    let pack_driver = pack_driver(start.directory.clone());
    // a world's content packs are fetched from the directory the player signed in with
    // (`--directory`, as `main` reads it for Steam); the browser fetches from its own origin
    #[cfg(not(target_arch = "wasm32"))]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(d) = args.iter().position(|a| a == "--directory").and_then(|i| args.get(i + 1)) {
            vox_world::packs::set_directory(d);
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables))]
    let start_edit = start.edit;
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    let start_intro = start.intro && !start.watch;
    let bevel_on = start.bevel;
    let default_level = if cfg!(target_arch = "wasm32") { Level::Medium } else { Level::High };
    // `auto` is opt-in: the default's budgets do not move unless it is asked for
    let quality = start.quality.as_deref().map(|q| q.trim().to_ascii_lowercase());
    let (level, auto_quality_on) = match quality.as_deref() {
        None | Some("") => (default_level, false),
        Some("auto") => (default_level, true),
        Some(q) => match Level::parse(q) {
            Some(l) => (l, false),
            None => {
                vox_world::note!("[quality] {q:?} is not low, medium, high or auto; using the default");
                (default_level, false)
            }
        },
    };
    // screenshots at a set size (`VOX_SCREENSHOT_SIZE=960x540`), so pictures stay comparable
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut window = bevy::window::WindowResolution::default();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((w, h)) = std::env::var("VOX_SCREENSHOT_SIZE").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.trim().parse::<u32>().ok()?.clamp(320, 3840), h.trim().parse::<u32>().ok()?.clamp(240, 2160)))
    }) {
        window = bevy::window::WindowResolution::new(w, h);
    }
    // measurement mode (native only, `VOX_FRAME_LOG`): frames are timed, so vsync must not cap them
    #[cfg(not(target_arch = "wasm32"))]
    let frame_log = measure::Config::from_env();
    #[cfg(target_arch = "wasm32")]
    let frame_log: Option<()> = None;
    #[cfg(not(target_arch = "wasm32"))]
    let steam_env = SteamEnv { deck: std::env::var("SteamDeck").ok(), os: std::env::var("SteamOS").ok() };
    #[cfg(target_arch = "wasm32")]
    let steam_env = SteamEnv::default();
    let present_mode = if frame_log.is_some() { bevy::window::PresentMode::AutoNoVsync } else { bevy::window::PresentMode::AutoVsync };
    // the display settings (display.rs). A measurement run or a picture (`VOX_SCREENSHOT`) keeps the
    // defaults: its frame times and pictures are compared with others', so the player's window mode,
    // frame limit and brightness do not apply to it. The browser's settings are the defaults too
    // (`Start::display` is not in the page's JSON, so it is always the default there).
    let plain_run = frame_log.is_some() || std::env::var_os("VOX_SCREENSHOT").is_some();
    let (window_mode, winit, brightness) = if plain_run {
        (bevy::window::WindowMode::Windowed, bevy::winit::WinitSettings::game(), 0.0)
    } else {
        (
            display::window_mode(start.display.window.as_deref()),
            display::winit_settings(start.display.fps),
            display::brightness_stops(start.display.brightness),
        )
    };
    let mut outdoors = outdoors::Outdoors::default();
    outdoors.brightness = brightness;
    let mut app = App::new();
    // before AssetPlugin builds the default source; only with `--pack`, so a plain start is unchanged
    #[cfg(not(target_arch = "wasm32"))]
    if vox_world::files::has_overlays() {
        let (id, source) = overlay_reader::PackReader::source(assets.clone());
        app.register_asset_source(id, source);
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Vox".into(),
                    resolution: window,
                    present_mode,
                    mode: window_mode,
                    canvas: start.canvas.clone(),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    ..default()
                }),
                ..default()
            })
            // no asset has a .meta file: looking for one would cost a request per asset in the
            // browser (each a 404 in the console)
            .set(AssetPlugin { file_path: assets, meta_check: bevy::asset::AssetMetaCheck::Never, ..default() })
            .set(TaskPluginThreads::plugin()),
    )
    .add_plugins((
        MaterialPlugin::<blocks::BlockMaterial>::default(),
        MaterialPlugin::<blocks::WaterMaterial>::default(),
        MaterialPlugin::<blocks::FlameMaterial>::default(),
        MaterialPlugin::<outdoors::SkyMaterial>::default(),
        MaterialPlugin::<outdoors::FloorMaterial>::default(),
        MaterialPlugin::<outdoors::RainMaterial>::default(),
        MaterialPlugin::<portals::PortalMaterial>::default(),
    ))
    .add_plugins((vox_world::far_march::FarMarchPlugin, FrameTimeDiagnosticsPlugin::default(), vox_world::input::InputPlugin, vox_world::voice::plugin::VoicePlugin, vox_world::hud::HudPlugin, vox_world::wheel::WheelPlugin, vox_world::menu::MenuPlugin, vox_world::props::PropPlugin, vox_world::fluid::FluidPlugin, vox_world::biomes::BiomePlugin, vox_world::plants::PlantsPlugin, vox_world::fire_draw::FirePlugin, vox_world::icicles::IciclesPlugin, vox_world::ambience::AmbiencePlugin, vox_world::works_sound::WorksSoundPlugin))
    // the agents the server moves (ai-navigation.md section 6): a call of its own, the tuple above is full
    .add_plugins(vox_world::agents::AgentsPlugin)
    // ground cover from the biome table (docs/design/procgen.md, pgn.19); its own call, the tuple above is at its limit
    .add_plugins(vox_world::cover::CoverPlugin)
    // wildlife drawn on a planet (docs/design/procgen.md, pgn.22); its own call, as the cover's is
    .add_plugins(vox_world::wildlife::WildlifePlugin)
    // witnesses drawn as a faint hollow ghost (docs/design/witness.md)
    .add_plugins(vox_world::ghost::GhostPlugin)
    // the session's performance record (perf.rs): a second at a time, and the link's events
    .add_plugins(perf::PerfPlugin)
    // F3 shows the last second's numbers (overlay.rs); off until it is pressed
    .add_plugins(overlay::OverlayPlugin)
    .insert_resource(ClearColor(Color::srgb(0.93, 0.94, 0.96)))
    .insert_resource(winit)
    .insert_resource(steam_env)
    .insert_resource({
        let profile = start.detail.as_deref().and_then(vox_world::detail::Profile::parse).unwrap_or_else(vox_world::detail::Profile::native);
        let (detail, problems) = profile.detail().with_overrides(&start.far);
        for problem in problems {
            vox_world::note!("[detail] {problem}");
        }
        detail
    })
    .insert_resource(
        // the start decides the token: on the desktop a launch code refused as expired is
        // `None` here, and must not fall back to the one `new` read from `--token`/`VOX_TOKEN`
        world::WorldClient::new(Some(start.url.clone()), start.name.clone())
            .with_start_token(start.token.clone())
            .watching(start.watch),
    )
    .insert_resource(WorldRender { level, shadows: true, outdoors: false, env_maps: !cfg!(target_arch = "wasm32") })
    .insert_resource(LocalAvatar { model: start.model.clone(), fallback: "models/blue.glb".into(), ..default() })
    // watching: nobody to spawn
    .insert_resource(Me { spawned: start.watch, ..default() })
    .insert_resource(start)
    .insert_resource(outdoors)
    // the packs the world names, and the driver that fetches them (packs.rs, R4.5)
    .init_resource::<vox_world::signed_packs::WorldPacks>()
    .insert_non_send(pack_driver)
    .init_resource::<portals::Portals>()
    .init_resource::<vox_world::entities::WorldEntities>()
    .init_resource::<world::FarDraw>()
    .init_resource::<world::FarStats>()
    .init_resource::<world::MeshBudget>()
    .add_systems(Startup, (blocks::setup, setup, spawn_fps.run_if(playing)))
    // the block packs for this device replace the fallback arrays once they are read (P2.9)
    .add_systems(Update, (materials::swap_packs, vox_world::signed_packs::drive_packs, vox_world::ui_fonts::swap_faces))
    .add_systems(
        Update,
        (load_me, walk, world::receive, world::attach, world::controls, world::remesh, world::far_rings, world::hide_far_chunks, world::hud).chain(),
    )
    .add_systems(Update, (world::camera, world::weather).after(world::controls))
    .add_systems(Update, (outdoors::update, outdoors::weather_look, outdoors::relief_to_blocks).chain().after(world::camera))
    .add_systems(Update, portals::update.after(world::camera).after(world::receive))
    .add_systems(Update, (dress, pose::load_remotes, report, update_fps.run_if(playing), fit_ui_scale))
    .add_systems(
        PostUpdate,
        (world::send_pose, world::apply_others).chain().before(bevy::transform::TransformSystems::Propagate),
    );
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, (web::fetch_wanted, web::fetch_packs, web::remember_position.after(world::controls)));
    if auto_quality_on {
        app.add_systems(Update, auto_quality);
    }
    // bevelled characters are opt-in (`--bevel on`): without it the bevel pass is not registered,
    // and no atlas is painted (the pass paints it on the first marked mesh)
    if bevel_on {
        app.insert_resource(vox_world::bevel::Bevel::new(true, vox_world::bevel::Look::default()))
            .insert_resource(vox_world::bevel::BevelInputs { studio_on: true, level, rebuilds_per_frame: BEVEL_REBUILDS_PER_FRAME })
            .add_systems(PostUpdate, (bevel_level, vox_world::bevel::apply::<With<vox_world::bevel::Bevellable>>).chain().after(vox_world::fluid::adopt));
    }
    // the editor talks to a page, so it exists only in the browser: its commands come in before
    // the editor acts, its events go out after it
    #[cfg(target_arch = "wasm32")]
    if start_edit {
        app.add_plugins(vox_world::editor::EditorPlugin);
        app.add_systems(Update, (web::take_commands.before(vox_world::editor::EditorSystems), web::send_events.after(vox_world::editor::EditorSystems)));
    }
    // the studio intro, over the world while it connects and loads; not when the picture or the
    // frame times are what this run is for
    #[cfg(not(target_arch = "wasm32"))]
    if start_intro && std::env::var_os("VOX_SCREENSHOT").is_none() && frame_log.is_none() {
        intro::play_in_game(&mut app, intro::ink_drop::INTRO);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(path) = std::env::var("VOX_SCREENSHOT") {
        app.insert_resource(ShotAt { path, after: std::env::var("VOX_SCREENSHOT_AFTER").ok().and_then(|v| v.parse().ok()).unwrap_or(6.0), taken: None })
            .add_systems(Update, screenshot);
    }
    // the render diagnostics (GPU time per pass) are what the frame log reads
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(config) = frame_log {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin)
            .insert_resource(measure::FrameLog::new(config))
            .add_systems(Last, measure::record);
    }
    app
}

/// Adds a witness run to an app from `app()`: the runner's script steps go through the game, one per
/// frame, and its log and pictures go to the runner's folder (docs/design/witness.md section 5). The
/// returned `Outcome` is read by `main` after the app has ended: the exit code is the run's verdict.
#[cfg(not(target_arch = "wasm32"))]
pub fn witness_app(app: &mut App, runner: witness::Runner) -> witness::Outcome {
    let outcome = runner.outcome();
    app.insert_resource(runner).add_systems(Update, witness::run.after(world::receive).before(world::controls));
    outcome
}

/// For checking the screen without looking: `VOX_SCREENSHOT=shot.png` saves a picture of the
/// window `VOX_SCREENSHOT_AFTER` seconds (6) after the world is ready and drawn, then quits.
/// `VOX_SCREENSHOT_DO="time:17;look:200:-10;camera:behind"` runs those `world:` commands first
/// (the control page's, without `world:`), `VOX_SCREENSHOT_SIZE=960x540` sets the window's
/// size, and `VOX_SCREENSHOT_CLEAN=1` leaves the HUD out: the
/// README's pictures are made this way (`tools/dev/screenshots.sh`).
/// `VOX_TIME=<hours>` (native only) holds that hour of day through every world a recording
/// crosses (`vox-world`'s `outdoors`), whatever the wall clock says.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource)]
struct ShotAt {
    path: String,
    after: f64,
    taken: Option<f64>,
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn screenshot(
    mut commands: Commands,
    mut w: ResMut<world::WorldClient>,
    ui: Query<Entity, (With<Node>, Without<ChildOf>)>,
    mut gizmos: ResMut<GizmoConfigStore>,
    mut shot: ResMut<ShotAt>,
    mut ready_at: Local<Option<f64>>,
    mut exit: MessageWriter<AppExit>,
    mut menus: ResMut<vox_world::menu::Menus>,
    mut wheels: ResMut<vox_world::wheel::Wheels>,
) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    use vox_world::menu::Screen;
    let now = w.now();
    // wait for the world to be drawn, not just to have arrived
    if !w.settled() && ready_at.is_none() {
        return;
    }
    if std::env::var("VOX_SCREENSHOT_CLEAN").is_ok_and(|v| !v.is_empty() && v != "0") {
        // every piece of the HUD hangs off a root node: take them all away; and the outline
        // round the block in sight (a gizmo)
        for e in &ui {
            commands.entity(e).despawn();
        }
        gizmos.config_mut::<DefaultGizmoConfigGroup>().0.enabled = false;
    }
    let ready = *ready_at.get_or_insert_with(|| {
        if let Ok(list) = std::env::var("VOX_SCREENSHOT_DO") {
            w.cmds.extend(list.split(';').map(str::trim).filter(|c| !c.is_empty()).map(String::from));
        }
        // VOX_SCREENSHOT_MENU=pause|blocks|controls|settings|emotes-screen|wheel|emotes (or report-text, below): with that
        // menu or wheel open
        use vox_world::wheel::WheelKind;
        match std::env::var("VOX_SCREENSHOT_MENU").as_deref() {
            Ok("wheel") => wheels.scripted = Some((WheelKind::Blocks, Vec2::new(70.0, 70.0))),
            Ok("emotes") => wheels.scripted = Some((WheelKind::Emotes, Vec2::new(70.0, 70.0))),
            _ => {}
        }
        let screen = match std::env::var("VOX_SCREENSHOT_MENU").as_deref() {
            Ok("pause") => Some(Screen::Pause),
            Ok("blocks") => Some(Screen::Inventory),
            Ok("controls") => Some(Screen::Controls),
            Ok("settings") => Some(Screen::Settings),
            Ok("emotes-screen") => Some(Screen::Emotes),
            _ => None,
        };
        if let Some(s) = screen {
            menus.open(s);
        }
        now
    });
    // VOX_SCREENSHOT_MENU=report-text: the Send a report screen's Show everything, once the
    // one-time report screen is up with its files read
    if std::env::var("VOX_SCREENSHOT_MENU").as_deref() == Ok("report-text")
        && menus.top() == Some(Screen::Report)
        && !menus.report.texts.is_empty()
    {
        menus.open_text();
    }
    match shot.taken {
        None if now - ready >= shot.after => {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(shot.path.clone()));
            shot.taken = Some(now);
        }
        Some(t) if now - t > 2.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// Playing, not watching: the frame rate is for players.
fn playing(start: Res<Start>) -> bool {
    !start.watch
}

#[derive(Component)]
struct FpsText;

/// The frame rate, top right.
fn spawn_fps(mut commands: Commands) {
    commands.spawn((
        Text::new("-- fps"),
        TextFont { font_size: bevy::text::FontSize::Px(14.0), ..default() },
        TextColor(Color::srgb(1.0, 0.55, 0.1)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            right: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.55)),
        FpsText,
    ));
}

/// Auto quality (`--quality auto`): counts the frames in windows of `AUTO_WINDOW_S` real seconds and
/// steps `WorldRender.level` down one step when a window runs under `AUTO_MIN_FPS` (the rule is
/// `vox_world::detail::auto_level`). It never raises the level. Shadows and volumetric fog read the
/// level each frame (`outdoors.rs`, `portals.rs`), so a step takes them too. At `Low` the camera
/// also loses its bloom and HDR, as the avatar's does.
fn auto_quality(
    mut render: ResMut<WorldRender>,
    real: Res<Time<Real>>,
    // the real time the window began, and the frames counted in it
    mut window: Local<(f32, u32)>,
    cams: Query<Entity, With<WorldCamera>>,
    mut commands: Commands,
) {
    let now = real.elapsed_secs();
    window.1 += 1;
    let span = now - window.0;
    if span < vox_world::detail::AUTO_WINDOW_S {
        return;
    }
    let rate = window.1 as f32 / span;
    if let Some(next) = vox_world::detail::auto_level(render.level, rate, now) {
        render.level = next;
        vox_world::note!("[quality] stepped down to {} ({rate:.0} fps)", next.name());
        if next == Level::Low {
            for cam in &cams {
                commands.entity(cam).remove::<(Bloom, Hdr, ColorGrading, bevy::post_process::dof::DepthOfField)>();
            }
        }
    }
    *window = (now, 0);
}

fn update_fps(diagnostics: Res<DiagnosticsStore>, mut q: Query<&mut Text, With<FpsText>>) {
    let Some(fps) = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()) else {
        return;
    };
    for mut t in &mut q {
        t.0 = format!("{fps:.0} fps");
    }
}

/// Bloom that only emissive surfaces and the sun reach.
///
/// `Bloom::NATURAL` has a threshold of 0, so every bright pixel blooms and a white wall in
/// sunlight glows like a lamp. A lit surface lands near 1 after the exposure
/// (`outdoors::exposure_ev100`), and the emissive materials are authored well above it: the
/// dimmest, `lumen_plaster`, is 2.2, and `lamp_brass` is 6, `magma_lava` 7 and `fire_hearth` 8
/// (`data/materials.json`). A threshold of 1.6 therefore sits above anything the sun lights and
/// below the dimmest thing that glows, with a soft edge so a surface that crosses it does not
/// pop (docs/design/light.md 1.2). A sunlit white top face lands somewhere near 2 (the sun's 6,500
/// lux through the exposure, plus the ambient), so snow and the palette's off-white anchor do bloom
/// a little; that is the price of `lumen_plaster` at 2.2 glowing at all, and it is the compromise
/// this threshold makes.
///
/// The composite mode becomes `Additive`. `Bloom::NATURAL` conserves energy, which multiplies the
/// picture by `1 - intensity` and gives the light back from the bloom image; with a threshold,
/// almost nothing reaches that image, so the whole frame would be about 15 per cent darker
/// (bevy_post_process's own documentation calls the composite mode a must-change once the
/// prefilter is not the default).
fn emissive_bloom() -> Bloom {
    Bloom {
        prefilter: bevy::post_process::bloom::BloomPrefilter { threshold: 1.6, threshold_softness: 0.4 },
        composite_mode: bevy::post_process::bloom::BloomCompositeMode::Additive,
        intensity: 0.2,
        ..Bloom::NATURAL
    }
}

/// A weak near-plane defocus: it should read as a camera being present, not as a blur.
///
/// The focus sits at 12 m and `max_depth` is the focus too, so everything beyond it counts as in
/// focus and the far field is never touched: this is a near-plane defocus, not a tilt-shift.
/// f/2 with the circle of confusion capped at 3 pixels gives, at 1080p, about 2.5 px of blur at
/// 4 m and the cap from about 3 m in. The camera sits 3.4 m behind the head
/// (`client::CAM_DIST`), so your own character softens by about 3 px as well, and so do the blocks
/// within reach; that is the effect, not a mistake, and the 3-pixel cap is what keeps it from
/// reading as a blur. (`aperture_f_stops` is the f-number, so a small
/// value is a *wide* aperture; 1.0 / 8.0 would be f/0.125 and would blur everything near.) The
/// gaussian mode costs less than bokeh and is what a weak defocus wants (docs/design/light.md 1.3).
fn near_focus() -> bevy::post_process::dof::DepthOfField {
    bevy::post_process::dof::DepthOfField {
        mode: bevy::post_process::dof::DepthOfFieldMode::Gaussian,
        focal_distance: 12.0,
        aperture_f_stops: 2.0,
        max_circle_of_confusion_diameter: 3.0,
        max_depth: 12.0,
        ..default()
    }
}

fn setup(mut commands: Commands, render: Res<WorldRender>) {
    // The far-march pass samples the depth the meshes wrote (`far_march.rs`), so the depth texture
    // needs TEXTURE_BINDING as well as the render attachment.
    let depth_usages = bevy::render::render_resource::TextureUsages::RENDER_ATTACHMENT
        | bevy::render::render_resource::TextureUsages::TEXTURE_BINDING;
    let mut cam = commands.spawn((
        Camera3d { depth_texture_usages: depth_usages.into(), ..default() },
        WorldCamera,
        // the HUD and menus draw on this camera, not on the highest-ordered one (the studio
        // intro's, which draws over the world while the game starts)
        bevy::ui::IsDefaultUiCamera,
        Tonemapping::TonyMcMapface,
        // the exposure and the grade follow the sky (`outdoors::update`); the exposure is a number
        // on the camera, so every level has it
        Exposure::default(),
        vox_world::outdoors::SkyGrade,
        Transform::from_xyz(0.0, 6.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // the grade is part of the tonemapping pass, but it is still one more thing to run; Low leaves
    // it off, and so do the two passes below (HDR and bloom, defocus). The browser's default level is
    // Medium, so it carries all of them.
    if render.level >= Level::Medium {
        cam.insert((Hdr, emissive_bloom(), ColorGrading::default(), near_focus()));
    }
    commands.spawn((
        DirectionalLight { illuminance: 8000.0, shadow_maps_enabled: render.shadows, ..default() },
        Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
        KeyLight,
    ));
}

/// Load your character and its clips; spawn it once loaded.
fn load_me(
    mut me: ResMut<Me>,
    mut local: ResMut<LocalAvatar>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut commands: Commands,
) {
    if me.spawned {
        return;
    }
    let h = me.gltf.get_or_insert_with(|| assets.load::<Gltf>(local.model.clone())).clone();
    let Some(gltf) = gltfs.get(&h) else { return };
    let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned()) else { return };
    // every clip in one graph: standing, walking, and the emotes, which the wheel picks by name
    let mut graph = AnimationGraph::new();
    let mut clips = vox_world::clips::add_clips(&mut graph, gltf, |_| true);
    clips.sort_by(|a, b| a.name.cmp(&b.name));
    for c in &clips {
        me.clips.insert(c.name.clone(), c.node);
    }
    let names: Vec<&str> = clips.iter().map(|c| c.name.as_str()).collect();
    me.idle = me.clips.get("Idle").copied();
    me.walk = me.clips.get("Walk").copied();
    me.graph = Some(graphs.add(graph));
    local.clips = names.iter().filter(|n| vox_world::emote::is_emote(n)).map(|n| n.to_string()).collect();
    let root = commands.spawn((WorldAssetRoot(scene), Transform::default(), Name::new("me"))).observe(on_ready).observe(vox_world::bevel::mark_bevellable).id();
    local.root = Some(root);
    local.gltf = Some(h);
    local.can_walk = me.walk.is_some();
    me.spawned = true;
}

/// Most meshes the bevel pass builds in one frame for models that come into view (`--bevel on`).
/// A distinct model's rebuild is a whole mesh on the main thread, so one a frame keeps the frame
/// budget; the cost is a few frames' delay before a new model is bevelled.
const BEVEL_REBUILDS_PER_FRAME: usize = 1;

/// Keeps the bevel pass's level in step with the draw level: auto quality can step down to Low,
/// where bevels are off. Runs only with `--bevel on`.
fn bevel_level(render: Res<WorldRender>, mut inputs: ResMut<vox_world::bevel::BevelInputs>) {
    if inputs.level != render.level {
        inputs.level = render.level;
    }
}

/// Your character is in the world: start its animation; its bare head (if it has one) stays
/// hidden unless it wears a hat.
fn on_ready(
    ready: On<WorldInstanceReady>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut players: Query<&mut AnimationPlayer>,
    mut me: ResMut<Me>,
    mut local: ResMut<LocalAvatar>,
    mut commands: Commands,
) {
    let Some(graph) = me.graph.clone() else { return };
    for e in children.iter_descendants(ready.entity) {
        if let Ok(mut player) = players.get_mut(e) {
            let mut t = AnimationTransitions::new();
            if let Some(idle) = me.idle {
                t.play(&mut player, idle, Duration::ZERO).repeat();
            }
            commands.entity(e).insert((AnimationGraphHandle(graph.clone()), t));
            me.player = Some(e);
        }
        if names.get(e).is_ok_and(|n| n.as_str() == "Head_bare") {
            commands.entity(e).insert(Visibility::Hidden);
        }
    }
    local.ready = me.player.is_some();
}

/// Walk or stand, as the world says; play an emote once when the wheel asks, until it ends or
/// you walk.
fn walk(
    mut me: ResMut<Me>,
    mut local: ResMut<LocalAvatar>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    // an emote asked for before the character is there is dropped, not played late
    let asked = local.emote.take();
    let Some(e) = me.player else { return };
    let Ok((mut p, mut t)) = players.get_mut(e) else { return };
    if let Some(name) = asked {
        match me.clips.get(&name).copied() {
            Some(c) => {
                t.play(&mut p, c, Duration::from_millis(180));
                me.emoting = Some(c);
            }
            None => vox_world::note!("[emote] this character has no clip named {name:?}"),
        }
        return;
    }
    // an emote that has played out goes back to standing (or walking)
    let ended = me.emoting.is_some_and(|c| p.animation(c).is_none_or(|a| a.is_finished()));
    if local.walking == me.walking && !ended {
        return;
    }
    me.emoting = None;
    me.walking = local.walking;
    let clip = if me.walking { me.walk } else { me.idle };
    if let Some(c) = clip {
        t.play(&mut p, c, Duration::from_millis(180)).repeat();
    }
}

/// Put on what you chose to wear, once your character is there: hats and face pieces on the
/// head, a held thing in the right hand (data/head_fit.json says where on each head).
fn dress(
    mut me: ResMut<Me>,
    start: Res<Start>,
    local: Res<LocalAvatar>,
    children: Query<&Children>,
    names: Query<&Name>,
    assets: Res<AssetServer>,
    mut vis: Query<&mut Visibility>,
    mut commands: Commands,
) {
    if me.dressed || !local.ready {
        return;
    }
    let Some(root) = local.root else { return };
    me.dressed = true;
    let file = local.model.rsplit('/').next().unwrap_or("").to_string();
    let json = |p: &str| {
        vox_world::files::read_string(&vox_world::files::base().join(p))
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .unwrap_or_default()
    };
    let wardrobe = json("data/wardrobe.json");
    let fit: Fit = load_fits().get(&file).copied().unwrap_or(DEFAULT_FIT);
    let bare = load_bare();
    let bare_top = bare.get(&file).copied();
    let mut head = None;
    let mut hand = None;
    let mut bare_head = None;
    for e in children.iter_descendants(root) {
        match names.get(e).map(|n| n.as_str()) {
            Ok("Head") => head = Some(e),
            Ok("LowerArm_R") => hand = Some(e),
            Ok("Head_bare") => bare_head = Some(e),
            _ => {}
        }
    }
    let items = wardrobe.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    for id in &start.wear {
        let Some(it) = items.iter().find(|i| i.get("id").and_then(|v| v.as_str()) == Some(id)) else { continue };
        let slot = it.get("slot").and_then(|v| v.as_str()).unwrap_or("");
        let Some(path) = it.get("file").and_then(|v| v.as_str()) else { continue };
        let scene = assets.load(GltfAssetLabel::Scene(0).from_asset(path.to_string()));
        let kind = match slot {
            "hat" => Slot::Hat,
            "face" => Slot::Face,
            _ => Slot::Hand,
        };
        if let (Slot::Hat, Some(_), Some(b)) = (kind, bare_top, bare_head) {
            // a character with its own cap takes it off for a hat
            if let Ok(mut v) = vis.get_mut(b) {
                *v = Visibility::Inherited;
            }
        }
        let parent = if kind == Slot::Hand { hand } else { head };
        let placed = Fit { top: hat_top(&fit, bare_top, bare_head.is_some()), ..fit };
        let (at, scale) = placement(kind, id.as_str(), &placed);
        let Some(p) = parent else { continue };
        commands.spawn((WorldAssetRoot(scene), Transform::from_translation(at).with_scale(Vec3::splat(scale)), ChildOf(p))).observe(vox_world::bevel::mark_bevellable);
    }
    // under a hat, the capped head gives way to the bare one
    if start.wear.iter().any(|id| items.iter().any(|i| i.get("id").and_then(|v| v.as_str()) == Some(id) && i.get("slot").and_then(|v| v.as_str()) == Some("hat"))) && bare_head.is_some() && bare.get(&file).is_some()
        && let Some(h) = head
    {
        for e in children.iter_descendants(h) {
            if names.get(e).is_ok_and(|n| n.as_str() == "Head_mesh" || n.as_str() == "Head_mesh.Voxel") {
                commands.entity(e).insert(Visibility::Hidden);
            }
        }
    }
}

/// Tell the page how it's going (the browser's loading screen), and when you're in.
fn report(w: Res<world::WorldClient>, mut said: Local<String>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let s = if w.ready { "ready".to_string() } else { w.status.clone() };
    if *said == s {
        return;
    }
    *said = s.clone();
    if w.ready {
        *done = true;
    }
    #[cfg(target_arch = "wasm32")]
    web::tell(&s);
    #[cfg(not(target_arch = "wasm32"))]
    if !s.is_empty() {
        vox_world::note!("[client] {s}");
    }
}

/// Where the player stands, for the page's bug reports: `{"x":…,"y":…,"z":…}` in blocks, one
/// decimal, or empty before they're in a world (or if the position isn't a real number).
#[cfg(any(target_arch = "wasm32", test))]
fn position_json(ready: bool, pos: [f32; 3]) -> String {
    if !ready || !pos.iter().all(|v| v.is_finite()) {
        return String::new();
    }
    format!("{{\"x\":{:.1},\"y\":{:.1},\"z\":{:.1}}}", pos[0], pos[1], pos[2])
}

/// Most editor commands queued between two frames.
#[cfg(any(target_arch = "wasm32", test))]
const MAX_QUEUED: usize = 256;

/// Most bytes of editor commands queued between two frames: a page cannot pile up a megabyte of
/// work (or a few huge commands) in one frame.
#[cfg(any(target_arch = "wasm32", test))]
const MAX_QUEUED_BYTES: usize = 1 << 20;

/// Whether a command of `size` bytes may join the queue that holds `count` commands of
/// `bytes` bytes in all.
#[cfg(any(target_arch = "wasm32", test))]
fn queue_admits(count: usize, bytes: usize, size: usize) -> bool {
    count < MAX_QUEUED && bytes.saturating_add(size) <= MAX_QUEUED_BYTES
}

/// The official vox pack: the id of `data/packs/vox.signed` (BLAKE3 of the signed file, 64 lower-case
/// hex digits). The test `the_official_pack_is_the_committed_signed_file` checks it against that file,
/// so a new signed file (signed-packs.md, R6.2) changes this with it.
#[cfg(any(target_arch = "wasm32", test))]
const OFFICIAL_VOX_PACK: &str = "cfd1cf899cbb30c4a75c781df1d7f3a633635df0f77a43fa23500b98c478887c";

/// The entry of the manifest `m` for `path`, if the pack holds that file. Its hash names where the
/// file is fetched from. The pack's paths drop `assets/` (tools/assets/pack_official.sh), so
/// `assets/blocks/tiles/x.png` is the entry `blocks/tiles/x.png`.
#[cfg(any(target_arch = "wasm32", test))]
fn entry_for<'a>(m: &'a vox_core::signed_pack::Manifest, path: &str) -> Option<&'a vox_core::signed_pack::Entry> {
    let pack_path = path.strip_prefix("assets/").unwrap_or(path);
    m.entries.iter().find(|e| e.path == pack_path)
}

/// The pack driver for this target, with its fetcher (packs.rs; signed-packs.md, step R4.5).
fn pack_driver(directory: Option<String>) -> vox_world::signed_packs::PackDriver {
    #[cfg(not(target_arch = "wasm32"))]
    let driver = vox_world::signed_packs::PackDriver::desktop(Box::new(native_packs::NativeFetcher::default()));
    #[cfg(target_arch = "wasm32")]
    let driver = vox_world::signed_packs::PackDriver::browser(Box::new(web::WebFetcher::default()));
    // the page's origin is the directory in the browser
    #[cfg(target_arch = "wasm32")]
    let directory = directory.or_else(|| web_sys::window().and_then(|w| w.location().origin().ok()));
    match directory.filter(|d| !d.trim().is_empty()) {
        Some(d) => driver.with_directory(d.trim_end_matches('/')),
        None => driver,
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native_packs {
    //! The desktop's pack fetcher (signed-packs.md, section 10): one thread per request, https
    //! only, redirects followed here (three at most, each checked), and every address a host
    //! resolves to checked before the connection is made.

    use std::io::{self, Read};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use ureq::config::Config;
    use ureq::http::Uri;
    use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
    use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
    use ureq::Agent;
    use vox_world::signed_packs::{Fetcher, Mailbox, forbidden};

    /// Redirects followed by hand, each under the same address and scheme rules.
    const MAX_REDIRECTS: u32 = 3;

    /// Ten minutes for the whole fetch, redirects included (the server's rule too).
    const WHOLE: Duration = Duration::from_secs(600);

    type Answers = Arc<Mutex<Mailbox<String, Result<Vec<u8>, String>>>>;

    /// Starts each request on its own thread and keeps the answer until [`Fetcher::take`] asks.
    #[derive(Default)]
    pub struct NativeFetcher {
        answers: Answers,
    }

    impl Fetcher for NativeFetcher {
        fn request(&mut self, url: &str, max_bytes: u64) {
            let answers = self.answers.clone();
            let url = url.to_string();
            // the epoch is noted now: an answer to a list that has changed since is dropped
            let epoch = answers.lock().unwrap_or_else(|e| e.into_inner()).epoch();
            std::thread::spawn(move || {
                let answer = get(&url, max_bytes);
                answers.lock().unwrap_or_else(|e| e.into_inner()).put(epoch, url, answer);
            });
        }

        fn take(&mut self, url: &str) -> Option<Result<Vec<u8>, String>> {
            self.answers.lock().unwrap_or_else(|e| e.into_inner()).take(&url.to_string())
        }

        fn forget(&mut self) {
            self.answers.lock().unwrap_or_else(|e| e.into_inner()).forget();
        }
    }

    /// The default resolver, with every address it finds checked. One refused address refuses the
    /// host, and the connection then goes to the addresses that were checked.
    struct Checked(DefaultResolver);

    impl std::fmt::Debug for Checked {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Checked")
        }
    }

    impl Resolver for Checked {
        fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
            let addrs = self.0.resolve(uri, config, timeout)?;
            if addrs.iter().any(|a| forbidden(a.ip())) {
                return Err(ureq::Error::Io(io::Error::new(io::ErrorKind::PermissionDenied, "the host's address is not allowed for packs")));
            }
            Ok(addrs)
        }
    }

    /// A GET of `url`, reading at most `max_bytes`. 10 seconds to connect, ten minutes in all.
    fn get(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        let started = Instant::now();
        let mut url = url.to_string();
        for _ in 0..=MAX_REDIRECTS {
            // what is left of the ten minutes, so the redirects share them rather than each taking ten
            let left = WHOLE.checked_sub(started.elapsed()).ok_or_else(|| format!("{url} took too long"))?;
            let agent = agent(left);
            let mut r = agent.get(url.as_str()).call().map_err(|e| format!("can't reach {url} ({e})"))?;
            let status = r.status().as_u16();
            if (300..400).contains(&status) {
                // only an absolute https address is followed; it is checked like the first one
                let to = r.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                if !to.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
                    return Err(format!("{url} redirects to an address that is not https"));
                }
                url = to;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(format!("{url} answered {status}"));
            }
            let mut bytes = Vec::new();
            r.body_mut().as_reader().take(max_bytes).read_to_end(&mut bytes).map_err(|e| format!("can't read {url} ({e})"))?;
            return Ok(bytes);
        }
        Err(format!("too many redirects from {url}"))
    }

    /// An agent for one hop, with `timeout` left for it. The environment's proxy is switched off: a
    /// proxy would connect to the name itself, so the addresses checked by `Checked` would not be the
    /// ones connected to (the same rule as the server's `no_proxy`, packs.rs in vox-server).
    fn agent(timeout: Duration) -> Agent {
        let config = Agent::config_builder()
            .proxy(None)
            .https_only(true)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10).min(timeout)))
            .timeout_global(Some(timeout))
            .build();
        Agent::with_parts(config, DefaultConnector::default(), Checked(DefaultResolver::default()))
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    //! The browser: fetch the game's files before starting, and others as they're wanted.

    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use vox_core::signed_pack::{Entry, Manifest, MAX_BODY_BYTES, check_file, key_hex, official_key, pack_id, verify};
    use vox_world::signed_packs::{Fetcher, Mailbox, OFFICIAL_HOST};
    use super::{OFFICIAL_VOX_PACK, entry_for};

    use bevy::prelude::ResMut;
    use super::queue_admits;
    use vox_world::editor::{EditorInbox, EditorOutbox, bridge::{self, Command, Event}};
    use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    pub async fn fetch(path: &str) -> Option<Vec<u8>> {
        let win = web_sys::window()?;
        let resp = JsFuture::from(win.fetch_with_str(&format!("/{path}"))).await.ok()?;
        let resp: web_sys::Response = resp.dyn_into().ok()?;
        if !resp.ok() {
            return None;
        }
        let buf = JsFuture::from(resp.array_buffer().ok()?).await.ok()?;
        Some(js_sys::Uint8Array::new(&buf).to_vec())
    }

    thread_local! {
        /// The official pack's manifest, once it has verified. `get` fetches the files it names by hash.
        static OFFICIAL: RefCell<Option<Manifest>> = const { RefCell::new(None) };
    }

    /// Fetches the official pack's signed manifest, checked against its id and the built-in official
    /// key, and keeps it for `get`. When it can't be had nothing is kept, and every file comes from
    /// the site as it did before the pack (signed-packs.md, R6.3).
    pub async fn fetch_official() {
        let url = format!("{OFFICIAL_HOST}/{OFFICIAL_VOX_PACK}");
        // the body cap and the 64 signature bytes, plus one so that a longer file reaches verify
        let bytes = match get_capped(&url, MAX_BODY_BYTES as u64 + 64 + 1).await {
            Ok(b) => b,
            Err(e) => {
                vox_world::note!("the official pack can't be had ({e}); files come from the site");
                return;
            }
        };
        if pack_id(&bytes).to_hex() != OFFICIAL_VOX_PACK {
            vox_world::note!("the official pack is not the file its id names; files come from the site");
            return;
        }
        let key = official_key();
        match verify(&bytes, |k| *k == key) {
            Ok(v) => OFFICIAL.with(|o| *o.borrow_mut() = Some(v.manifest)),
            Err(e) => vox_world::note!("the official pack's manifest is refused ({e}); files come from the site"),
        }
    }

    /// A file of the official pack, fetched by its hash and checked against its entry.
    async fn fetch_by_hash(entry: &Entry) -> Result<Vec<u8>, String> {
        let url = format!("{OFFICIAL_HOST}/{}", key_hex(&entry.hash));
        // one byte past the entry's length, so a longer file is refused by check_file; the wasm cap
        // applies whatever the entry says (as in WebFetcher)
        let max = entry.len.saturating_add(1).min(vox_core::signed_pack::max_file_bytes());
        let bytes = get_capped(&url, max).await?;
        check_file(entry, &bytes)?;
        Ok(bytes)
    }

    /// Fetch `path` into vox-world's files. A file the official pack holds comes by its hash; any
    /// other, or one the pack can't give, comes from the site as before.
    pub async fn get(path: &str) -> bool {
        if let Some(entry) = OFFICIAL.with(|o| o.borrow().as_ref().and_then(|m| entry_for(m, path).cloned())) {
            match fetch_by_hash(&entry).await {
                Ok(b) => {
                    vox_world::files::put(path, b);
                    return true;
                }
                Err(e) => vox_world::note!("{path}: {e}; fetching it from the site"),
            }
        }
        match fetch(path).await {
            Some(b) => {
                vox_world::files::put(path, b);
                true
            }
            None => false,
        }
    }

    /// Files the world asked for (a portal's level): fetch them in the background.
    pub fn fetch_wanted() {
        for p in vox_world::files::take_wanted() {
            spawn_local(async move {
                if !get(&p).await {
                    vox_world::files::put(&p, Vec::new());
                }
            });
        }
    }

    /// The browser's pack fetcher: each request is a task on the page's queue (no threads), and its
    /// answer waits in a map that the frame reads. The browser checks the origin and the CORS
    /// headers itself; the address rules of signed-packs.md section 10 are the server's job.
    #[derive(Default)]
    pub struct WebFetcher {
        answers: Rc<RefCell<Mailbox<String, Result<Vec<u8>, String>>>>,
    }

    impl Fetcher for WebFetcher {
        fn request(&mut self, url: &str, max_bytes: u64) {
            let answers = self.answers.clone();
            let url = url.to_string();
            // the browser holds every byte in memory, so the cap is the wasm one whatever the entry says
            let cap = max_bytes.min(vox_core::signed_pack::max_file_bytes());
            // the epoch is noted now: an answer to a list that has changed since is dropped
            let epoch = answers.borrow().epoch();
            spawn_local(async move {
                let answer = get_capped(&url, cap).await;
                answers.borrow_mut().put(epoch, url, answer);
            });
        }

        fn take(&mut self, url: &str) -> Option<Result<Vec<u8>, String>> {
            self.answers.borrow_mut().take(&url.to_string())
        }

        fn forget(&mut self) {
            self.answers.borrow_mut().forget();
        }
    }

    /// Reads `url` in pieces from its stream, and stops as soon as the bytes would pass `max`.
    async fn get_capped(url: &str, max: u64) -> Result<Vec<u8>, String> {
        let win = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = JsFuture::from(win.fetch_with_str(url))
            .await
            .map_err(|_| format!("can't reach {url}"))?
            .dyn_into()
            .map_err(|_| format!("no response from {url}"))?;
        if !resp.ok() {
            return Err(format!("{url} answered {}", resp.status()));
        }
        let body = resp.body().ok_or_else(|| format!("{url} sent no body"))?;
        let reader: web_sys::ReadableStreamDefaultReader = body.get_reader().dyn_into().map_err(|_| "no reader".to_string())?;
        // the length the server states, when it does, so the buffer is not grown (and copied) piece by
        // piece up to twice the cap; a longer body is still stopped at the cap below
        let stated = resp.headers().get("content-length").ok().flatten().and_then(|v| v.trim().parse::<u64>().ok());
        let mut out: Vec<u8> = Vec::with_capacity(stated.unwrap_or(0).min(max) as usize);
        loop {
            let step = JsFuture::from(reader.read()).await.map_err(|_| format!("can't read {url}"))?;
            let done = js_sys::Reflect::get(&step, &JsValue::from_str("done")).ok().and_then(|v| v.as_bool()).unwrap_or(true);
            if done {
                break;
            }
            let value = js_sys::Reflect::get(&step, &JsValue::from_str("value")).map_err(|_| format!("can't read {url}"))?;
            let piece = js_sys::Uint8Array::new(&value);
            let len = piece.length() as usize;
            if (out.len() as u64).saturating_add(len as u64) > max {
                let _ = reader.cancel();
                return Err(format!("{url} is longer than its entry says"));
            }
            let at = out.len();
            out.resize(at + len, 0);
            piece.copy_to(&mut out[at..]);
        }
        Ok(out)
    }

    /// `GET url` (a path on this page's origin), or why not.
    async fn fetch_url(url: &str) -> Result<Vec<u8>, String> {
        let win = web_sys::window().ok_or("no window")?;
        let resp = JsFuture::from(win.fetch_with_str(url)).await.map_err(|e| format!("{e:?}"))?;
        let resp: web_sys::Response = resp.dyn_into().map_err(|_| "not a response")?;
        if !resp.ok() {
            return Err(format!("the server answered {}", resp.status()));
        }
        let buf = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?).await.map_err(|e| format!("{e:?}"))?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }

    /// The pack files a world needs (`vox_world::packs`): fetch the URLs it asks for and hand back
    /// what came. The loader checks every size and hash; a slow or silent answer fails there.
    pub fn fetch_packs() {
        for url in vox_world::packs::take_requests() {
            spawn_local(async move {
                let answer = fetch_url(&url).await;
                vox_world::packs::deliver(&url, answer);
            });
        }
    }

    thread_local! {
        /// commands from the page, parsed, waiting for the app's next frame
        static COMMANDS: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
        /// the bytes of the commands in COMMANDS (their JSON), for the byte cap
        static QUEUED_BYTES: Cell<usize> = const { Cell::new(0) };
        /// whether this page started the app in edit mode (its commands are refused otherwise)
        static EDITING: Cell<bool> = const { Cell::new(false) };
        /// events the page has not heard yet because `window.vox_editor` did not exist
        static UNHEARD: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
        /// events are being handed to the page now (a handler that calls back must not reorder)
        static HANDING: Cell<bool> = const { Cell::new(false) };
        /// where the player stood last frame, as `position()` gives it (see `position_json`)
        static POSITION: RefCell<String> = const { RefCell::new(String::new()) };
    }

    /// Keeps the player's position for `position()`, each frame (a few dozen bytes).
    pub fn remember_position(w: bevy::prelude::Res<super::world::WorldClient>) {
        let now = super::position_json(w.ready, w.body.pos);
        POSITION.with(|p| *p.borrow_mut() = now);
    }

    /// Where the player stands, for the page's bug reports: `{"x":…,"y":…,"z":…}` in blocks, or
    /// an empty string before they're in a world.
    #[wasm_bindgen]
    pub fn position() -> String {
        POSITION.with(|p| p.borrow().clone())
    }

    /// The build's facts for the page's diagnostics (`build.rs` and the workspace version): the
    /// version, the commit (`unknown` when none was given), the wire protocol, the target and the
    /// profile, as a JSON object. No player data; the page checks it before it shows it.
    #[wasm_bindgen]
    pub fn build_info() -> String {
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "commit": env!("VOX_COMMIT"),
            "protocol": vox_core::wire::PROTOCOL,
            "target": env!("VOX_TARGET"),
            "profile": env!("VOX_PROFILE"),
        })
        .to_string()
    }

    /// Most events kept for a page that has not installed `vox_editor` yet; the oldest go first.
    const MAX_UNHEARD: usize = 1024;

    /// The page's `vox_editor(json)`, if it has installed one.
    fn editor_handler() -> Option<js_sys::Function> {
        let win = web_sys::window()?;
        js_sys::Reflect::get(&win, &JsValue::from_str("vox_editor")).ok()?.dyn_into::<js_sys::Function>().ok()
    }

    /// Hands the page the events it has not heard, in order, once it has `vox_editor`.
    fn flush_editor() {
        if HANDING.with(Cell::get) {
            return;
        }
        let Some(func) = editor_handler() else { return };
        HANDING.with(|h| h.set(true));
        while let Some(e) = UNHEARD.with(|q| q.borrow_mut().pop_front()) {
            let _ = func.call1(&JsValue::NULL, &JsValue::from_str(&bridge::event_json(&e)));
        }
        HANDING.with(|h| h.set(false));
    }

    /// Tell the page an editor event. Until the page has a `vox_editor` the events wait (the
    /// newest 1024), so the first ones (Ready, the snapshot) are not lost to a page that loads
    /// its editor a moment after the client starts.
    fn tell_editor(e: Event) {
        UNHEARD.with(|q| {
            let mut q = q.borrow_mut();
            if q.len() >= MAX_UNHEARD {
                q.pop_front();
            }
            q.push_back(e);
        });
        flush_editor();
    }

    /// A command from the page, as JSON. Queued for the next frame when this app is editing;
    /// refused to the page (as a `Refused` event, with its `ref` when that can be read)
    /// otherwise, when it can't be read, or when too many are queued already.
    #[wasm_bindgen]
    pub fn editor_command(json: String) {
        let refuse = |why: &str, text: String| {
            tell_editor(Event::Refused { id: 0, r#ref: bridge::ref_of(&json), why: why.into(), text })
        };
        if !EDITING.with(Cell::get) {
            return refuse("NotEditing", "this client didn't start in edit mode".into());
        }
        let command = match bridge::parse_command(&json) {
            Ok(c) => c,
            Err(text) => return refuse("Invalid", text),
        };
        let size = json.len();
        let queued = COMMANDS.with(|q| {
            let mut q = q.borrow_mut();
            let bytes = QUEUED_BYTES.with(Cell::get);
            if !queue_admits(q.len(), bytes, size) {
                false
            } else {
                q.push(command);
                QUEUED_BYTES.with(|b| b.set(bytes + size));
                true
            }
        });
        if !queued {
            refuse("TooFast", "too many editor commands at once".into());
        }
    }

    /// Moves the page's queued commands into the editor's inbox.
    pub fn take_commands(mut inbox: ResMut<EditorInbox>) {
        COMMANDS.with(|q| inbox.0.append(&mut q.borrow_mut()));
        QUEUED_BYTES.with(|b| b.set(0));
    }

    /// Sends the editor's events to the page, in order. An event is held only while the page has
    /// no `vox_editor` (it is handed over once one appears); a handler that throws drops that
    /// one event and the rest still go. Past 1024 held events the oldest are dropped, which a
    /// page avoids by installing `vox_editor` before it calls `start`.
    pub fn send_events(mut outbox: ResMut<EditorOutbox>) {
        for e in outbox.0.drain(..) {
            tell_editor(e);
        }
        flush_editor();
    }

    /// Tell the page: `vox_status(text)`, or `vox_ready()` once in.
    pub fn tell(s: &str) {
        let Some(win) = web_sys::window() else { return };
        let (f, arg) = if s == "ready" { ("vox_ready", None) } else { ("vox_status", Some(s)) };
        if let Ok(func) = js_sys::Reflect::get(&win, &JsValue::from_str(f)) {
            if let Some(func) = func.dyn_ref::<js_sys::Function>() {
                let _ = match arg {
                    Some(a) => func.call1(&JsValue::NULL, &JsValue::from_str(a)),
                    None => func.call0(&JsValue::NULL),
                };
            }
        }
    }

    /// Start in the browser: `start(JSON.stringify({url, token, name, model, wear, canvas}))`.
    #[wasm_bindgen]
    pub fn start(config: String) {
        let start: super::Start = match serde_json::from_str(&config) {
            Ok(s) => s,
            Err(e) => {
                tell(&format!("Couldn't start: {e}"));
                return;
            }
        };
        let start = start.from_token();
        EDITING.with(|e| e.set(start.edit));
        spawn_local(async move {
            tell("Fetching the world's blocks…");
            // the official manifest first: the files it names below come by their hashes
            fetch_official().await;
            let _ = get("data/blocks.json").await;
            // the shape variants (Palette::load reads them beside blocks.json); a missing file is none
            let _ = get("data/shapes.json").await;
            for f in ["data/head_fit.json", "data/bare_heads.json", "data/wardrobe.json"] {
                let _ = get(f).await;
            }
            // the fallback material arrays (blocks::setup) read the same PNGs per row of the index as
            // the desktop does, so the index is fetched first to name them; a face that names a
            // material needs no atlas tile, so only the other names (glass, water, fire) fetch tiles
            let _ = get("data/materials.json").await;
            let index = vox_world::files::read_string(std::path::Path::new("data/materials.json"))
                .and_then(|t| vox_world::materials::MaterialIndex::parse(&t).ok())
                .unwrap_or_else(vox_world::materials::MaterialIndex::empty);
            // one PNG set per array layer: a variant shares its base's layer and has no PNGs of its own,
            // so only the first row of each layer (the base) names files
            let mut seen_layers = std::collections::HashSet::new();
            let rows = index
                .rows()
                .iter()
                .filter(|r| seen_layers.insert(r.layer))
                .map(|r| (r.name.clone(), r.glow > 0.0))
                .collect::<Vec<_>>();
            let tiles: Vec<String> = vox_world::blocks::Palette::load(std::path::Path::new("data/blocks.json"))
                .map(|p| p.tiles())
                .unwrap_or_default()
                .into_iter()
                .filter(|t| index.slot(t).is_none())
                .collect();
            // a legacy tile's glow map (fire's, say) exists only for a block that glows: asking for the
            // others would only fill the console with 404s
            let glowing: std::collections::HashSet<String> = vox_world::blocks::Palette::load(std::path::Path::new("data/blocks.json"))
                .map(|p| {
                    p.defs
                        .iter()
                        .filter(|d| d.glow > 0.0)
                        .flat_map(|d| [d.top.clone(), d.side().to_string(), d.bottom().to_string()])
                        .collect()
                })
                .unwrap_or_default();
            let jobs: Vec<_> = tiles
                .iter()
                .flat_map(|t| {
                    let mut files = vec![format!("assets/blocks/tiles/{t}.png"), format!("assets/blocks/tiles/{t}.height.png")];
                    if glowing.contains(t) {
                        files.push(format!("assets/blocks/tiles/{t}.glow.png"));
                    }
                    files
                })
                .chain(rows.iter().flat_map(|(m, glows)| {
                    // the glow PNG only where the index says the material glows (as on the desktop,
                    // where it is optional)
                    let kinds: &[&str] = if *glows { &["colour", "normal", "height", "rough", "glow"] } else { &["colour", "normal", "height", "rough"] };
                    kinds.iter().map(move |k| format!("assets/blocks/materials/{m}.{k}.png")).collect::<Vec<_>>()
                }))
                .collect();
            for chunk in jobs.chunks(16) {
                let fs: Vec<_> = chunk.iter().map(|p| get(p)).collect();
                for f in fs {
                    let _ = f.await;
                }
            }
            tell("Starting…");
            super::app(start, "assets".into()).run();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::auth::{self, Character, Claims};

    #[test]
    fn a_path_maps_to_its_entrys_hash() {
        use vox_core::signed_pack::{Entry, Kind, Manifest, FORMAT};
        let entry = |path: &str, hash: u8| Entry { path: path.into(), kind: Kind::Data, format: "json".into(), px: 0, len: 1, hash: [hash; 32] };
        let m = Manifest {
            format: FORMAT,
            name: "vox".into(),
            version: 1,
            publisher: [7; 32],
            depends: Vec::new(),
            entries: vec![entry("data/blocks.json", 1), entry("data/props/a.voxp", 2)],
            mirrors: Vec::new(),
        };
        assert_eq!(entry_for(&m, "data/props/a.voxp").map(|e| e.hash), Some([2; 32]));
        assert_eq!(entry_for(&m, "data/blocks.json").map(|e| e.hash), Some([1; 32]));
        // a file the pack does not hold is fetched from the site, so no entry is found
        assert!(entry_for(&m, "data/shapes.json").is_none());
        assert!(entry_for(&m, "data/blocks").is_none());
    }

    #[test]
    fn an_assets_path_maps_to_the_pack_path_without_assets() {
        use vox_core::signed_pack::{Entry, Kind, Manifest, FORMAT};
        let entry = |path: &str, hash: u8| Entry { path: path.into(), kind: Kind::Image, format: "png".into(), px: 0, len: 1, hash: [hash; 32] };
        let m = Manifest {
            format: FORMAT,
            name: "vox".into(),
            version: 1,
            publisher: [7; 32],
            depends: Vec::new(),
            entries: vec![entry("blocks/tiles/x.png", 3)],
            mirrors: Vec::new(),
        };
        // the start-up list asks for assets/...; the pack names the same file without assets/
        assert_eq!(entry_for(&m, "assets/blocks/tiles/x.png").map(|e| e.hash), Some([3; 32]));
        assert!(entry_for(&m, "blocks/tiles/x.png").is_some());
        assert!(entry_for(&m, "assets/blocks/tiles/y.png").is_none());
    }

    #[test]
    fn the_official_pack_is_the_committed_signed_file() {
        use vox_core::signed_pack::{check_file, official_key, pack_id, verify};
        // the id names the committed file, and the file verifies with the built-in official key
        let signed: &[u8] = include_bytes!("../../../data/packs/vox.signed");
        assert_eq!(pack_id(signed).to_hex(), OFFICIAL_VOX_PACK);
        let key = official_key();
        let v = verify(signed, |k| *k == key).expect("the committed manifest verifies");
        // the files the browser names at start-up are in it, so they come by hash
        for p in ["data/blocks.json", "data/materials.json", "data/head_fit.json", "data/bare_heads.json", "data/wardrobe.json", "assets/blocks/tiles/ash.png", "assets/blocks/materials/acacia_bark.colour.png"] {
            assert!(entry_for(&v.manifest, p).is_some(), "{p} is in the official pack");
        }
        // and what it holds is what the repository holds: the browser takes these files from the
        // pack, so a data or font edit that was not re-signed (tools/assets/pack_official.sh, then
        // vox-pack sign) would leave it on the old file. Fonts are lower-cased in the pack.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fonts: Vec<std::path::PathBuf> = std::fs::read_dir(root.join("assets/fonts"))
            .expect("assets/fonts")
            .map(|e| e.expect("a font entry").path())
            .collect();
        for e in &v.manifest.entries {
            let file = if e.path.starts_with("data/") && !e.path.ends_with("readme.md") {
                root.join(&e.path)
            } else if let Some(name) = e.path.strip_prefix("fonts/") {
                let found = fonts.iter().find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_lowercase() == name));
                found.unwrap_or_else(|| panic!("{} has no file in assets/fonts", e.path)).clone()
            } else if let Some(rest) = e.path.strip_prefix("blocks/") {
                // the block tiles and materials (pack_official.sh drops assets/ from the path)
                root.join("assets/blocks").join(rest)
            } else {
                continue;
            };
            let bytes = std::fs::read(&file).unwrap_or_else(|_| panic!("{} is in the pack but not at {}", e.path, file.display()));
            assert!(
                check_file(e, &bytes).is_ok(),
                "{} differs from the signed pack: rebuild it (tools/assets/pack_official.sh) and sign it",
                e.path
            );
        }
    }

    #[test]
    fn position_for_reports() {
        assert_eq!(position_json(true, [12.34, -5.0, 1000.06]), r#"{"x":12.3,"y":-5.0,"z":1000.1}"#);
        assert_eq!(position_json(false, [1.0, 2.0, 3.0]), "");
        assert_eq!(position_json(true, [f32::NAN, 0.0, 0.0]), "");
        assert_eq!(position_json(true, [f32::INFINITY, 0.0, 0.0]), "");
    }

    #[test]
    fn the_editor_queue_is_capped_by_count_and_bytes() {
        assert!(queue_admits(0, 0, 100));
        assert!(!queue_admits(MAX_QUEUED, 0, 1));
        assert!(queue_admits(MAX_QUEUED - 1, 0, 1));
        assert!(queue_admits(0, MAX_QUEUED_BYTES - 10, 10));
        assert!(!queue_admits(0, MAX_QUEUED_BYTES - 10, 11));
        assert!(!queue_admits(0, usize::MAX, 1));
    }

    #[test]
    fn a_token_says_who_you_are() {
        let claims = Claims {
            account: 1,
            name: "Sam".into(),
            character: Character { model: "models/judge.glb".into(), wear: vec!["crown".into()] },
            issued: 0,
            expires: 10,
        };
        let token = auth::sign(&claims, &auth::key_from_seed([1; 32]));
        let s = Start { url: "ws://x/ws".into(), token: Some(token), ..default() }.from_token();
        assert_eq!((s.name.as_str(), s.model.as_str()), ("Sam", "models/judge.glb"));
        assert_eq!(s.wear, vec!["crown"]);
        // nothing to go on: someone to be anyway
        let s = Start { url: "ws://x/ws".into(), ..default() }.from_token();
        assert_eq!(s.model, "models/reporter.glb");
    }

    #[test]
    fn the_browser_start_token_reaches_the_world() {
        // the page sends `token` in its Start JSON (`start` above); it goes through `from_token`
        // and then `with_start_token`, as on the desktop
        let s: Start = serde_json::from_str(r#"{"url":"ws://x/ws","token":"page-token"}"#).unwrap();
        let s = s.from_token();
        assert_eq!(world::WorldClient::default().with_start_token(s.token.clone()).token.as_deref(), Some("page-token"));
        let s: Start = serde_json::from_str(r#"{"url":"ws://x/ws"}"#).unwrap();
        assert_eq!(world::WorldClient::default().with_start_token(s.from_token().token).token, None);
    }
}

/// Bevy's threads for this game. The chunk and far-ring meshes are made on the async compute
/// threads (`vox_world::client`'s jobs), which Bevy caps at four and a quarter of the cores: on a
/// many-core desktop half the cores go to them, at most twelve, so a world loads as fast as the
/// machine allows. The file and network work (the IO threads) is light here, so it keeps two, and
/// the systems keep the rest (6 of 16 threads). The browser has one thread whatever this says.
struct TaskPluginThreads;

impl TaskPluginThreads {
    fn plugin() -> bevy::app::TaskPoolPlugin {
        let mut options = bevy::app::TaskPoolOptions::default();
        options.async_compute.percent = 0.5;
        options.async_compute.max_threads = 12;
        options.io.max_threads = 2;
        bevy::app::TaskPoolPlugin { task_pool_options: options }
    }
}

/// Measurement mode (native only): `VOX_FRAME_LOG=<path.csv>` times the frames, and the GPU time
/// of the far field's passes, for a while after the world settles. It writes a row per frame to
/// the CSV, a summary to `<path>.summary.txt`, prints one line to the log and quits.
///
/// Environment (all optional but the first):
/// - `VOX_FRAME_LOG`: the CSV file.
/// - `VOX_FRAME_LABEL`: names the run in the summary (default `unlabelled`).
/// - `VOX_FRAME_WARMUP`: seconds from the world settling to the first row (default 6).
/// - `VOX_FRAME_FRAMES`: rows recorded (default 600).
/// - `VOX_MEASURE_DO`: `world:` commands run once when settled, `;`-separated, as in
///   `VOX_SCREENSHOT_DO` (e.g. `goto:10:20:30;look:90:-10`).
/// - `VOX_WALK=<metres>:<seconds>`: while recording, teleport this far along +x every so many
///   seconds (`goto`, so a server that checks moves needs `--trust-moves`).
///
/// GPU times need a device with timestamp queries (Vulkan or DX12); elsewhere they are NaN and
/// the CSV leaves them empty. Bevy asks for every feature the adapter has by default
/// (`WgpuSettingsPriority::Functionality`), so nothing is forced here.
#[cfg(not(target_arch = "wasm32"))]
mod measure {
    use std::fmt::Write as _;
    use std::path::PathBuf;

    use bevy::{
        app::AppExit,
        diagnostic::{DiagnosticPath, DiagnosticsStore},
        prelude::*,
    };
    use vox_world::{client as world, far_tree::FarTreeData};

    /// The CSV's header; [`csv_row`] writes its columns in this order.
    pub const CSV_HEADER: &str = "frame,frame_ms,gpu_main_opaque_ms,gpu_far_march_ms,gpu_main_transparent_ms,far_ms,far_rings,far_backlog,far_meshed,far_roots,far_words,far_build_ms,rss_kb,mesh_ms,mesh_backlog,chunks_in,bytes_in,light_in";

    /// Frames over these, in ms: 60 and 30 frames a second.
    const OVER_60FPS_MS: f64 = 16.7;
    const OVER_30FPS_MS: f64 = 33.3;

    /// What a measurement run does, from the environment.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Config {
        /// the CSV file; the summary goes beside it as `<path>.summary.txt`
        pub path: PathBuf,
        /// names the run in the summary
        pub label: String,
        /// seconds from the world settling to the first recorded row
        pub warmup: f64,
        /// rows recorded (at least one)
        pub frames: usize,
        /// `world:` commands run once when the world settles
        pub commands: Vec<String>,
        /// `(metres, seconds)`: teleport this far along +x every so many seconds while recording
        pub walk: Option<(f32, f64)>,
    }

    impl Config {
        /// The run the environment asks for, or None when `VOX_FRAME_LOG` is unset or empty.
        pub fn from_env() -> Option<Config> {
            let path = std::env::var("VOX_FRAME_LOG").ok().filter(|p| !p.trim().is_empty())?;
            Some(Config {
                path: PathBuf::from(path),
                label: std::env::var("VOX_FRAME_LABEL").ok().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).unwrap_or_else(|| "unlabelled".into()),
                warmup: env_parse("VOX_FRAME_WARMUP").unwrap_or(6.0),
                frames: env_parse::<usize>("VOX_FRAME_FRAMES").unwrap_or(600).max(1),
                commands: std::env::var("VOX_MEASURE_DO")
                    .unwrap_or_default()
                    .split(';')
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(String::from)
                    .collect(),
                walk: std::env::var("VOX_WALK").ok().and_then(|v| parse_walk(&v)),
            })
        }
    }

    fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
        std::env::var(name).ok()?.trim().parse().ok()
    }

    /// `VOX_WALK`'s `<metres>:<seconds>`: both positive numbers, or nothing.
    fn parse_walk(v: &str) -> Option<(f32, f64)> {
        let (metres, seconds) = v.split_once(':')?;
        let metres: f32 = metres.trim().parse().ok()?;
        let seconds: f64 = seconds.trim().parse().ok()?;
        (metres.is_finite() && seconds.is_finite() && metres > 0.0 && seconds > 0.0).then_some((metres, seconds))
    }

    /// One recorded frame. A GPU time is NaN when the GPU did not time that pass.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Row {
        pub frame: usize,
        /// real time between this frame and the last, ms
        pub frame_ms: f64,
        pub gpu_main_opaque_ms: f64,
        pub gpu_far_march_ms: f64,
        pub gpu_main_transparent_ms: f64,
        /// the far field's system time this frame, ms
        pub far_ms: f64,
        pub far_rings: usize,
        pub far_backlog: usize,
        pub far_meshed: usize,
        /// the far tree: roots, words, and how long the last build took (ms)
        pub far_roots: usize,
        pub far_words: usize,
        pub far_build_ms: f64,
        /// resident memory, kB (Linux; 0 elsewhere)
        pub rss_kb: u64,
        /// the link's work this frame (see `LinkSeen`): mesh time in ms, the chunks still waiting
        /// to be meshed, the chunks and light updates taken in, and the bytes taken in
        pub mesh_ms: f64,
        pub mesh_backlog: usize,
        pub chunks_in: usize,
        pub bytes_in: u64,
        pub light_in: usize,
    }

    /// When the world was first ready and first settled, in seconds from the app's start; None
    /// if it never was.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Times {
        pub ready_s: Option<f64>,
        pub settled_s: Option<f64>,
    }

    /// The link's totals as the last frame saw them (`LinkStats::total`, never reset), so each
    /// frame's share is a plain difference; perf.rs's once-a-second reset can't race it.
    #[derive(Default)]
    struct LinkSeen {
        total: world::LinkTotals,
    }

    /// One frame's share of the link's work, as the row takes it.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct LinkFrame {
        bytes_in: u64,
        chunks_in: usize,
        light_in: usize,
        mesh_ms: f64,
        mesh_backlog: usize,
    }

    impl LinkSeen {
        /// This frame's link work: the totals' increase since the last frame.
        fn step(&mut self, s: &world::LinkStats) -> LinkFrame {
            let (now, was) = (s.total, self.total);
            self.total = now;
            LinkFrame {
                bytes_in: now.bytes_in.saturating_sub(was.bytes_in),
                chunks_in: usize::try_from(now.chunks_in.saturating_sub(was.chunks_in)).unwrap_or(usize::MAX),
                light_in: usize::try_from(now.light_in.saturating_sub(was.light_in)).unwrap_or(usize::MAX),
                mesh_ms: (now.mesh_ms - was.mesh_ms).max(0.0),
                // the backlog is a level, not a count, so it is read as it is
                mesh_backlog: s.mesh_backlog as usize,
            }
        }
    }

    /// A number for the CSV: three decimals, or an empty cell when it is not a number.
    fn cell(v: f64) -> String {
        if v.is_finite() { format!("{v:.3}") } else { String::new() }
    }

    /// One CSV line for `r`, in [`CSV_HEADER`]'s order.
    pub fn csv_row(r: &Row) -> String {
        [
            r.frame.to_string(),
            cell(r.frame_ms),
            cell(r.gpu_main_opaque_ms),
            cell(r.gpu_far_march_ms),
            cell(r.gpu_main_transparent_ms),
            cell(r.far_ms),
            r.far_rings.to_string(),
            r.far_backlog.to_string(),
            r.far_meshed.to_string(),
            r.far_roots.to_string(),
            r.far_words.to_string(),
            cell(r.far_build_ms),
            r.rss_kb.to_string(),
            cell(r.mesh_ms),
            r.mesh_backlog.to_string(),
            r.chunks_in.to_string(),
            r.bytes_in.to_string(),
            r.light_in.to_string(),
        ]
        .join(",")
    }

    /// The numbers that are numbers (NaN marks a missing measurement), sorted.
    fn finite_sorted(values: &[f64]) -> Vec<f64> {
        let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        v
    }

    /// The median (the mean of the two middle values when the count is even); NaN when empty.
    pub fn median(values: &[f64]) -> f64 {
        let v = finite_sorted(values);
        match v.len() {
            0 => f64::NAN,
            n if n % 2 == 1 => v[n / 2],
            n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
        }
    }

    /// The nearest-rank percentile `p` (0 to 100); NaN when empty.
    pub fn percentile(values: &[f64], p: f64) -> f64 {
        let v = finite_sorted(values);
        if v.is_empty() {
            return f64::NAN;
        }
        // rank = ceil(p * n / 100), written so that exact percentages stay exact
        let rank = (p * v.len() as f64 / 100.0).ceil() as usize;
        v[rank.clamp(1, v.len()) - 1]
    }

    /// The largest number; NaN when there is none.
    pub fn max(values: &[f64]) -> f64 {
        finite_sorted(values).last().copied().unwrap_or(f64::NAN)
    }

    /// How many numbers are over `limit`.
    pub fn count_over(values: &[f64], limit: f64) -> usize {
        values.iter().filter(|v| v.is_finite() && **v > limit).count()
    }

    /// A time for the log and the summary: three decimals, or `n/a`.
    fn shown(v: f64) -> String {
        if v.is_finite() { format!("{v:.3}") } else { "n/a".into() }
    }

    fn shown_opt(v: Option<f64>) -> String {
        v.map_or_else(|| "n/a".into(), shown)
    }

    /// The one line the log shows for a run.
    pub fn headline(config: &Config, rows: &[Row], times: &Times) -> String {
        let frame: Vec<f64> = rows.iter().map(|r| r.frame_ms).collect();
        let far: Vec<f64> = rows.iter().map(|r| r.gpu_far_march_ms).collect();
        format!(
            "[measure] label={} frames={} median={} p95={} max={} gpu_far_march_median={} settled_s={}",
            config.label,
            rows.len(),
            shown(median(&frame)),
            shown(percentile(&frame, 95.0)),
            shown(max(&frame)),
            shown(median(&far)),
            shown_opt(times.settled_s),
        )
    }

    /// The summary file's text: frame time and each GPU pass, with the far field's build time, the
    /// load times (when the world was ready and settled), and the link's mesh work and bytes.
    pub fn summary(config: &Config, rows: &[Row], times: &Times) -> String {
        let column = |f: fn(&Row) -> f64| -> Vec<f64> { rows.iter().map(f).collect() };
        let mut out = String::new();
        let _ = writeln!(out, "label: {}", config.label);
        let _ = writeln!(out, "frames: {}", rows.len());
        let _ = writeln!(out, "ready_s: {}", shown_opt(times.ready_s));
        let _ = writeln!(out, "settled_s: {}", shown_opt(times.settled_s));
        let series = [
            ("frame_ms", column(|r| r.frame_ms)),
            ("gpu_main_opaque_ms", column(|r| r.gpu_main_opaque_ms)),
            ("gpu_far_march_ms", column(|r| r.gpu_far_march_ms)),
            ("gpu_main_transparent_ms", column(|r| r.gpu_main_transparent_ms)),
            ("far_ms", column(|r| r.far_ms)),
            ("mesh_ms", column(|r| r.mesh_ms)),
        ];
        for (name, values) in &series {
            let _ = writeln!(
                out,
                "{name}: median {} p95 {} max {}",
                shown(median(values)),
                shown(percentile(values, 95.0)),
                shown(max(values)),
            );
        }
        let frame = &series[0].1;
        let _ = writeln!(out, "frames over {OVER_60FPS_MS} ms: {}", count_over(frame, OVER_60FPS_MS));
        let _ = writeln!(out, "frames over {OVER_30FPS_MS} ms: {}", count_over(frame, OVER_30FPS_MS));
        let _ = writeln!(out, "far build_ms max: {}", shown(max(&column(|r| r.far_build_ms))));
        let _ = writeln!(out, "rss_kb max: {}", rows.iter().map(|r| r.rss_kb).max().unwrap_or(0));
        let _ = writeln!(out, "mesh_backlog max: {}", rows.iter().map(|r| r.mesh_backlog).max().unwrap_or(0));
        // the link's bytes over the recorded seconds (the rows' frame times add up to them)
        let seconds = rows.iter().map(|r| r.frame_ms).sum::<f64>() / 1000.0;
        let kb: f64 = rows.iter().map(|r| r.bytes_in as f64).sum::<f64>() / 1024.0;
        let _ = writeln!(out, "kb_in_per_s: {}", if seconds > 0.0 { shown(kb / seconds) } else { "n/a".into() });
        out
    }

    /// The run's state: what it does, the rows so far, and when the world settled.
    #[derive(Resource)]
    pub struct FrameLog {
        config: Config,
        pub rows: Vec<Row>,
        /// when the world was first settled (real seconds since start); the warm-up counts from it
        pub started: Option<f64>,
        /// the next walk step (real seconds) and the x it teleports to, in blocks
        walk: Option<(f64, f32)>,
        done: bool,
        /// the link's counters as the last frame saw them (see `LinkSeen`)
        seen: LinkSeen,
        /// when the world was first ready and first settled
        pub times: Times,
    }

    impl FrameLog {
        pub fn new(config: Config) -> FrameLog {
            FrameLog { config, rows: Vec::new(), started: None, walk: None, done: false, seen: LinkSeen::default(), times: Times::default() }
        }
    }

    /// The latest GPU time of a render span, from the path `RenderDiagnosticsPlugin` writes
    /// (`render/<span>/elapsed_gpu`); NaN when the GPU did not time it this frame.
    fn gpu_ms(store: &DiagnosticsStore, span: &str) -> f64 {
        store.get(&DiagnosticPath::new(format!("render/{span}/elapsed_gpu"))).and_then(|d| d.value()).unwrap_or(f64::NAN)
    }

    /// The `VmRSS:` figure (kB) in the text of `/proc/self/status`.
    fn parse_vmrss(status: &str) -> Option<u64> {
        status.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.split_whitespace().next()).and_then(|n| n.parse().ok())
    }

    /// Resident memory in kB; 0 where it is not read (only Linux has `/proc/self/status`).
    fn resident_kb() -> u64 {
        #[cfg(target_os = "linux")]
        {
            std::fs::read_to_string("/proc/self/status").ok().and_then(|s| parse_vmrss(&s)).unwrap_or(0)
        }
        #[cfg(not(target_os = "linux"))]
        {
            0
        }
    }

    /// Runs in `Last`. Once the world settles it queues the `VOX_MEASURE_DO` commands; after the
    /// warm-up it records a row each frame (and walks, if asked); when the rows are in it writes
    /// the files and quits. Reading in `Last` sees the render work of the frame before, which is
    /// when the GPU times of this frame are synced.
    pub fn record(
        mut log: ResMut<FrameLog>,
        mut w: ResMut<world::WorldClient>,
        diagnostics: Res<DiagnosticsStore>,
        time: Res<Time<Real>>,
        stats: Res<world::FarStats>,
        tree: Option<Res<FarTreeData>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        if log.done {
            return;
        }
        let now = time.elapsed_secs_f64();
        // each time is taken on the first frame it is true, warm-up or not
        if log.times.ready_s.is_none() && w.ready {
            log.times.ready_s = Some(now);
        }
        if log.times.settled_s.is_none() && w.settled() {
            log.times.settled_s = Some(now);
        }
        // read every frame, not only the recorded ones, so each row is one frame's increase
        let link = log.seen.step(&w.stats);
        let started = match log.started {
            Some(t) => t,
            None => {
                if !w.settled() {
                    return;
                }
                log.started = Some(now);
                w.cmds.extend(log.config.commands.iter().cloned());
                return;
            }
        };
        if now - started < log.config.warmup {
            return;
        }

        if let Some((metres, every)) = log.config.walk {
            let (next, x) = log.walk.get_or_insert((now + every, w.body.pos[0]));
            if now >= *next {
                // a step is one metres' worth of blocks; the next waits a full interval, so a
                // slow frame does not buy a burst of steps
                *x += metres / vox_core::BLOCK_M;
                *next = now + every;
                let [_, y, z] = w.body.pos;
                let step = format!("goto:{:.4}:{:.4}:{:.4}", *x, y, z);
                w.cmds.push(step);
            }
        }

        let empty = FarTreeData::default();
        let tree: &FarTreeData = tree.as_deref().unwrap_or(&empty);
        let row = Row {
            frame: log.rows.len() + 1,
            frame_ms: time.delta_secs_f64() * 1000.0,
            gpu_main_opaque_ms: gpu_ms(&diagnostics, "main_opaque_pass_3d"),
            gpu_far_march_ms: gpu_ms(&diagnostics, "far_march_pass"),
            gpu_main_transparent_ms: gpu_ms(&diagnostics, "main_transparent_pass_3d"),
            far_ms: f64::from(stats.ms_last_frame),
            far_rings: stats.rings,
            far_backlog: stats.backlog,
            far_meshed: stats.meshed_last_frame,
            far_roots: tree.roots,
            far_words: tree.words.len(),
            far_build_ms: f64::from(tree.build_ms),
            rss_kb: resident_kb(),
            mesh_ms: link.mesh_ms,
            mesh_backlog: link.mesh_backlog,
            chunks_in: link.chunks_in,
            bytes_in: link.bytes_in,
            light_in: link.light_in,
        };
        log.rows.push(row);
        if log.rows.len() < log.config.frames {
            return;
        }

        log.done = true;
        let mut csv = String::from(CSV_HEADER);
        csv.push('\n');
        for r in &log.rows {
            csv.push_str(&csv_row(r));
            csv.push('\n');
        }
        let summary_path = PathBuf::from(format!("{}.summary.txt", log.config.path.display()));
        let text = summary(&log.config, &log.rows, &log.times);
        match std::fs::write(&log.config.path, csv) {
            Ok(()) => vox_world::note!("[measure] wrote {}", log.config.path.display()),
            Err(e) => vox_world::note!("[measure] could not write {}: {e}", log.config.path.display()),
        }
        match std::fs::write(&summary_path, &text) {
            Ok(()) => vox_world::note!("[measure] wrote {}", summary_path.display()),
            Err(e) => vox_world::note!("[measure] could not write {}: {e}", summary_path.display()),
        }
        vox_world::note!("{}", headline(&log.config, &log.rows, &log.times));
        exit.write(AppExit::Success);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn median_of_odd_and_even_counts() {
            assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
            assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
            assert_eq!(median(&[7.0]), 7.0);
        }

        #[test]
        fn percentile_is_nearest_rank() {
            let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
            assert_eq!(percentile(&hundred, 95.0), 95.0);
            assert_eq!(percentile(&hundred, 100.0), 100.0);
            let twenty: Vec<f64> = (1..=20).map(f64::from).collect();
            assert_eq!(percentile(&twenty, 95.0), 19.0);
            assert_eq!(percentile(&[5.0], 95.0), 5.0);
        }

        #[test]
        fn missing_values_are_left_out() {
            let v = [10.0, f64::NAN, 20.0];
            assert_eq!(median(&v), 15.0);
            assert_eq!(max(&v), 20.0);
            assert_eq!(count_over(&v, 15.0), 1);
        }

        #[test]
        fn empty_input_has_no_statistics() {
            assert!(median(&[]).is_nan());
            assert!(percentile(&[], 95.0).is_nan());
            assert!(max(&[f64::NAN]).is_nan());
            assert_eq!(count_over(&[], 16.7), 0);
        }

        #[test]
        fn count_over_is_strict() {
            let v = [16.0, 16.7, 16.8, 33.3, 40.0];
            assert_eq!(count_over(&v, 16.7), 3);
            assert_eq!(count_over(&v, 33.3), 1);
        }

        #[test]
        fn csv_row_has_one_cell_per_header_column() {
            let row = Row {
                frame: 3,
                frame_ms: 16.5,
                gpu_main_opaque_ms: 0.25,
                gpu_far_march_ms: f64::NAN,
                gpu_main_transparent_ms: f64::NAN,
                far_words: 42,
                rss_kb: 1000,
                ..Row::default()
            };
            let line = csv_row(&row);
            assert_eq!(line.split(',').count(), CSV_HEADER.split(',').count());
            assert_eq!(line, "3,16.500,0.250,,,0.000,0,0,0,0,42,0.000,1000,0.000,0,0,0,0");
        }

        #[test]
        fn summary_and_headline_show_the_numbers() {
            let config = Config { path: "x.csv".into(), label: "void".into(), warmup: 6.0, frames: 3, commands: vec![], walk: None };
            let rows: Vec<Row> = [10.0, 20.0, 40.0]
                .iter()
                .enumerate()
                .map(|(i, &ms)| Row {
                    frame: i + 1,
                    frame_ms: ms,
                    gpu_far_march_ms: 1.0,
                    gpu_main_opaque_ms: f64::NAN,
                    gpu_main_transparent_ms: f64::NAN,
                    ..Row::default()
                })
                .collect();
            let times = Times { ready_s: Some(1.25), settled_s: Some(2.5) };
            assert_eq!(
                headline(&config, &rows, &times),
                "[measure] label=void frames=3 median=20.000 p95=40.000 max=40.000 gpu_far_march_median=1.000 settled_s=2.500"
            );
            let text = summary(&config, &rows, &times);
            assert!(text.contains("ready_s: 1.250\n"), "{text}");
            assert!(text.contains("settled_s: 2.500\n"), "{text}");
            assert!(text.contains("mesh_backlog max: 0\n"), "{text}");
            assert!(text.contains("kb_in_per_s: 0.000\n"), "{text}");
            assert!(text.contains("frames over 16.7 ms: 2\n"), "{text}");
            assert!(text.contains("frames over 33.3 ms: 1\n"), "{text}");
            assert!(text.contains("gpu_far_march_ms: median 1.000 p95 1.000 max 1.000\n"), "{text}");
            assert!(text.contains("gpu_main_opaque_ms: median n/a p95 n/a max n/a\n"), "{text}");
        }

        #[test]
        fn walk_needs_two_positive_numbers() {
            assert_eq!(parse_walk("1.5:2"), Some((1.5, 2.0)));
            assert_eq!(parse_walk("0:2"), None);
            assert_eq!(parse_walk("1"), None);
            assert_eq!(parse_walk("1:-3"), None);
        }

        #[test]
        fn link_step_reads_each_frames_increase() {
            let mut seen = LinkSeen::default();
            let total = world::LinkTotals { bytes_in: 900, chunks_in: 3, light_in: 2, mesh_ms: 4.5 };
            let mut stats = world::LinkStats { mesh_backlog: 7, total, ..Default::default() };
            let first = seen.step(&stats);
            assert_eq!((first.bytes_in, first.chunks_in, first.light_in, first.mesh_ms, first.mesh_backlog), (900, 3, 2, 4.5, 7));
            let again = seen.step(&stats);
            assert_eq!((again.bytes_in, again.chunks_in, again.light_in, again.mesh_ms), (0, 0, 0, 0.0));
            assert_eq!(again.mesh_backlog, 7, "the backlog is a level and stays");
            // perf.rs zeroes the per-second counters; the totals go on, so nothing is lost or counted twice
            stats.bytes_in = 0;
            stats.total.bytes_in += 50;
            assert_eq!(seen.step(&stats).bytes_in, 50);
        }

        #[test]
        fn vmrss_is_read_from_status_text() {
            let status = "Name:\tvox\nVmPeak:\t  999 kB\nVmRSS:\t   12345 kB\nThreads:\t9\n";
            assert_eq!(parse_vmrss(status), Some(12345));
            assert_eq!(parse_vmrss("Name:\tvox\n"), None);
        }
    }
}
