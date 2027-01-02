//! The desktop client: `vox-client --token <launch code> [--world ws://host:7780/ws]`.
//!
//! The launch code comes from the directory's page ("Copy launch code"); it says who you are
//! and what you look like. Without one, `--model models/dog.glb --name Sam` joins a world
//! that lets guests in. `--world` defaults to the Void at vox.fail (`--world
//! ws://127.0.0.1:7780/ws` for one on this machine). `--detail browser` or `--detail mobile`
//! draws and keeps as little as a browser or a phone would (`vox_world::detail`), to try them;
//! `--detail high` draws farther (192 m of full detail) on a machine with cores and a GPU to spare.
//! On a Steam Deck (Steam sets `SteamDeck=1`) the client takes `--detail deck` by itself: three far
//! rings, 96 m of full detail, no multisampling, and Medium quality with `auto` on; naming another
//! `--detail` or `--quality` overrides it.
//! `--render-scale <0.25 to 1>` draws the window's surface at that share of its size (`VOX_RENDER_SCALE`
//! too); on the Deck the window is its panel's 1280x800 whatever the compositor's scale factor.
//! `--upscaler <off|fsr1|fsr2|dlss|bilinear>` (`VOX_UPSCALER`; `dlss` needs a build with the `dlss` feature and an
//! NVIDIA RTX GPU, else it runs `fsr2`; `--dlss-quality <auto|dlaa|quality|balanced|performance|ultra>`) draws the 3D view at the render scale (`--render-scale`, default
//! 0.67 with an upscaler) and upscales it to the window with AMD's FSR 1 (`vox_world::upscale`); the HUD
//! stays at full size. `--sharpness <0 to 1>` (`VOX_SHARPNESS`) is its sharpening. A start is
//! `off` unless the flag, the variable or settings.toml's `upscaler` says otherwise; the Deck preset
//! starts with `fsr1` at Quality.
//! `--quality <low|medium|high|auto>` sets the draw level; `auto` steps down by itself while the
//! frame rate stays low, and never up. `--bevel on` draws the characters bevelled (the block
//! rig's bevels, `vox_world::bevel`); off by default, and `--bevel off` says so outright.
//! `--far-<key> <value>` (or `--far-<key>=<value>`) overrides one of its far-field numbers, such
//! as `--far-march 0` or `--far-march_m 1500`; `VOX_FAR_<KEY>` in the environment does the same,
//! and the command line wins. The keys are in `vox_world::detail::OVERRIDE_KEYS`.
//!
//! `--pack <dir>` (repeatable, or `--pack=<dir>`) puts an unpacked resource pack folder, one holding
//! a `pack.json`, over the game's files: block tiles, ambience and fonts that a pack lists are read
//! from it instead of `assets/`, the last `--pack` first. A pack that is not a resource pack, is
//! for another protocol, or does not match its `pack.json` is left out, and `vox.log` says why.
//! The browser client takes no packs.
//!
//! The studio intro plays first, over the world while it loads (`vox_client::intro`); any key,
//! click or button skips it, and `--no-intro` (or `VOX_NO_INTRO=1`) leaves it out.
//!
//! `--data-dir <path>` (or `--data-dir=<path>`) is the player's folder: the log, `controls.json`,
//! `voice.json`, `settings.toml`, saved levels and the saved sign-in code. It does what `VOX_HOME`
//! does, and the flag wins over the variable. A launcher profile uses it to keep its own folder.
//!
//! `settings.toml` in that folder (`vox_settings::Settings`) gives defaults for the graphics flags:
//! `[graphics]` takes `detail` (`desktop`, `browser`, `mobile`, `high` or `deck`), `intro` (`false` leaves the intro
//! out), `upscaler` (`off`, `fsr1`, `fsr2` or `dlss`; off if unset), `upscale_quality` (`native`, `quality`,
//! `balanced`, `performance` or `ultra`), `anti_aliasing` (`off`, `msaa`, `fxaa` or `smaa`; `--aa`), `frame_generation` (`on` or `off`; off if unset; `--frame-generation`) and `sharpness` (0 to 1), and a `[graphics.far]` table of the same keys as `--far-<key>`. A flag or environment
//! variable that is given wins over the file; a value the file gets wrong is ignored and
//! `vox.log` says so. The browser client has no such file.
//!
//! `--steam-sign-in` (or Steam starting the game) signs in with the Steam client's ticket instead
//! of a token, through the directory (`--directory`, default `https://vox.fail`). It needs the
//! `steam` feature (`steam.rs`); without it the start says so and goes on as a guest.
//!
//! `VOX_STEAM_PRESENCE=on` shows your world to your Steam friends ("In Vox: <world>", Steam's rich
//! presence, `steam.rs`). It is off unless it is set to `on`, and it needs the `steam` feature too.
//!
//! `--witness` starts witness mode (docs/design/witness.md): the sign-in token is a witness token,
//! from `VOX_WITNESS_TOKEN`, or from the directory with `--witness-login <name>` and the password in
//! `VOX_WITNESS_PASSWORD` (never on the command line). Nothing from it is saved, and a witness start
//! that cannot sign in exits with code 2. Without `--directory` and without a token it joins as a
//! guest named by `--name`, as local play does. `--witness` also leaves the intro out.
//!
//! `--play-login <name>` (with `--directory` and `--script`, and the password in `VOX_PLAY_PASSWORD`,
//! never on the command line) signs in as a normal player for a script run: the script then runs
//! without `--witness`, so the character may enter a dungeon (a witness may not). The password goes
//! only to the `--directory` given. Nothing from it is saved, the intro is left out, and it cannot be
//! combined with `--witness`.
//!
//! `--witness --script <file> --out <dir>` runs a witness script (section 5): one step per frame,
//! logged to `<dir>/witness.log` (default `./witness-out`), with its pictures beside it. Exit 0 when
//! every check held, 1 when an `expect` or `until` failed or the app ended before the script did, 2
//! when the script does not read or parse or the sign-in fails.
//!
//! Without a token on the command line, the client uses a `vox://login/<code>` link if one is
//! given (the site's "Open in the desktop app" button), else the code saved by an earlier start
//! (`launch.rs`). A code given by `--token` or `VOX_TOKEN` is saved for the next start; a link's
//! code is used for that start only. With `VOX_TOKEN_NOSAVE=1`, a `VOX_TOKEN` code is used for that
//! start only and not saved (the desktop launcher passes its codes this way). An expired code is
//! ignored and the next source is tried.

// a release build on Windows opens no console window beside the game (as vox_stream)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// the log file, crash records and support bundles: the desktop's only (the browser runs the
// library, and its reports go through the site's form)
#[cfg(not(target_arch = "wasm32"))]
mod applog;
#[cfg(not(target_arch = "wasm32"))]
mod launch;
#[cfg(not(target_arch = "wasm32"))]
mod steam;
// witness mode's sign-in (`--witness`, docs/design/witness.md section 2)
#[cfg(not(target_arch = "wasm32"))]
mod witness_login;

use std::path::PathBuf;

/// Where the Void is.
const DEFAULT_WORLD: &str = "wss://vox.fail/w/7780/ws";
/// The directory that exchanges a Steam ticket for a launch token (`--directory` to change it).
#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_DIRECTORY: &str = "https://vox.fail";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // before the log opens, because the log lives in this folder
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = data_dir_arg(&args) {
        applog::set_data_dir(dir);
    }
    // a support bundle is made before the log opens: opening it moves vox.log to vox.prev.log
    #[cfg(not(target_arch = "wasm32"))]
    if args.iter().any(|a| a == "--support-bundle" || a.starts_with("--support-bundle=")) && flag_path(&args, "--support-bundle").is_none() {
        // as the servers do: a bare flag is a mistake, not a request to start the game
        eprintln!("--support-bundle needs a path: --support-bundle <file.zip>");
        std::process::exit(2);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(out) = flag_path(&args, "--support-bundle") {
        std::process::exit(match applog::support_bundle(&out) {
            Ok(bytes) => {
                println!("support bundle: {} ({bytes} bytes)", out.display());
                0
            }
            Err(e) => {
                eprintln!("support bundle: {e}");
                1
            }
        });
    }
    // first, so that what happens after it (and any panic) reaches vox.log
    #[cfg(not(target_arch = "wasm32"))]
    applog::init();
    // settings, bindings and levels share vox.log's folder (the program's, or the player's own
    // for a Steam or macOS install: applog::user_dir)
    #[cfg(not(target_arch = "wasm32"))]
    vox_world::files::set_user_dir(applog::user_dir());
    #[cfg(not(target_arch = "wasm32"))]
    let graphics = load_graphics();
    #[cfg(target_arch = "wasm32")]
    let graphics = vox_settings::Graphics::default();
    #[cfg(not(target_arch = "wasm32"))]
    let display = load_display();
    #[cfg(target_arch = "wasm32")]
    let display = vox_settings::Display::default();
    let arg = |k: &str| flag_value(&args, k);
    let root = find_root();
    vox_world::files::set_base(root.clone());
    #[cfg(not(target_arch = "wasm32"))]
    vox_world::files::set_overlays(load_packs(&pack_args(&args), &root));
    #[cfg(not(target_arch = "wasm32"))]
    load_look_packs(&pack_args(&args));
    // a witness run's script is read before anything connects: a bad script stops the start here
    #[cfg(not(target_arch = "wasm32"))]
    let mut witness = witness_runner(&args);
    #[cfg(not(target_arch = "wasm32"))]
    let (token, name) = native_identity(&args, &arg, witness.as_mut());
    #[cfg(target_arch = "wasm32")]
    let token = arg("--token").or_else(|| std::env::var("VOX_TOKEN").ok()).filter(|t| !t.trim().is_empty());
    #[cfg(target_arch = "wasm32")]
    let name = arg("--name").unwrap_or_default();
    let start = vox_client::Start {
        url: vox_world::client::ws_url(&arg("--world").unwrap_or_else(|| DEFAULT_WORLD.into())),
        token,
        name,
        // a witness is the black ghost cat to everyone (the server sends that look whatever this
        // asks for); the same model here, so its own picture matches what the others see
        model: if args.iter().any(|a| a == "--witness") { "models/cat.glb".into() } else { arg("--model").unwrap_or_default() },
        wear: arg("--wear").map(|w| w.split(',').map(String::from).collect()).unwrap_or_default(),
        canvas: None,
        // --watch: look at the world without joining it
        watch: args.iter().any(|a| a == "--watch"),
        // the in-world editor is a page feature: only the browser client starts it
        edit: false,
        detail: arg("--detail").or_else(|| graphics.detail.clone()),
        // `low`, `medium`, `high` or `auto` (vox_client `auto_quality`); unset keeps the platform's level
        quality: arg("--quality"),
        render_scale: arg("--render-scale"),
        // the flag, else the variable, else settings.toml (the lib reads the variables after these)
        upscaler: arg("--upscaler").or_else(|| env_word("VOX_UPSCALER")).or_else(|| graphics.upscaler.clone()),
        sharpness: arg("--sharpness").or_else(|| env_word("VOX_SHARPNESS")).or_else(|| graphics.sharpness.map(|v| v.to_string())),
        dlss_quality: arg("--dlss-quality"),
        upscale_quality: graphics.upscale_quality.clone(),
        aa: arg("--aa").or_else(|| env_word("VOX_AA")).or_else(|| graphics.anti_aliasing.clone()),
        frame_generation: arg("--frame-generation").or_else(|| env_word("VOX_FRAME_GENERATION")).or_else(|| graphics.frame_generation.clone()),
        far: far_with_defaults(&graphics, far_overrides(&args)),
        bevel: bevel_flag(arg("--bevel").as_deref()),
        intro: intro_on(args.iter().any(|a| a == "--no-intro" || a == "--witness" || a == "--play-login" || a.starts_with("--play-login=")), std::env::var("VOX_NO_INTRO").ok().as_deref(), graphics.intro),
        // the desktop's directory (the browser build uses its page's origin instead)
        #[cfg(not(target_arch = "wasm32"))]
        directory: Some(arg("--directory").unwrap_or_else(|| DEFAULT_DIRECTORY.into())),
        #[cfg(target_arch = "wasm32")]
        directory: None,
        display,
    }
    .from_token();
    // Steam's rich presence (steam.rs): only when the player turned it on (off by default). Started
    // here, after the sign-in and before the app is built, for the reasons in `start_presence`
    #[cfg(not(target_arch = "wasm32"))]
    let presence = steam::start_presence(steam::presence_asked(std::env::var("VOX_STEAM_PRESENCE").ok().as_deref()));
    let mut app = vox_client::app(start, root.join("assets").to_string_lossy().into_owned());
    #[cfg(not(target_arch = "wasm32"))]
    steam::add_presence(&mut app, presence);
    #[cfg(not(target_arch = "wasm32"))]
    let outcome = witness.map(|runner| vox_client::witness_app(&mut app, runner));
    let exit = app.run();
    // a witness run's exit code is its runner's verdict, not the app's exit. The runner is dropped by
    // the time the app is (inside `run`, or by the `drop` below), and its `Drop` records an end the
    // script did not reach, so the verdict is set before it is read.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(outcome) = outcome {
        drop(app);
        // only a plain success or the runner's own verdict removes run.json (applog::clean_exit); an
        // error the runner did not cause keeps its crash record
        if exit.is_success() || outcome.own() {
            applog::clean_exit();
        }
        // no verdict cannot happen after the drop above; if it did, the run did not finish: exit 2
        let code = outcome.verdict().map_or(2, |v| vox_client::witness::exit_code(&v));
        std::process::exit(i32::from(code));
    }
    // only a clean exit removes run.json (applog::clean_exit); anything else is a run to report
    #[cfg(not(target_arch = "wasm32"))]
    if exit.is_success() {
        applog::clean_exit();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = exit;
}

/// The folder given as `--data-dir <path>` or `--data-dir=<path>`. A following flag is not a value;
/// an empty one is no value.
#[cfg(not(target_arch = "wasm32"))]
fn data_dir_arg(args: &[String]) -> Option<PathBuf> {
    flag_path(args, "--data-dir")
}

/// The value of `flag`, given as `flag <value>` or `flag=<value>`. The second form must not fall
/// back to the flag's default: `--directory=...` would otherwise send a sign-in, with its password
/// or Steam ticket, to the default directory. `flag <value>` takes the next argument as it always
/// did; an empty `flag=` is no value.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let eq = format!("{flag}=");
    args.iter().enumerate().find_map(|(i, a)| {
        if a == flag {
            args.get(i + 1).cloned()
        } else {
            a.strip_prefix(eq.as_str()).filter(|v| !v.is_empty()).map(String::from)
        }
    })
}

/// The path given after `flag` (as `flag <path>` or `flag=<path>`), with the same rules as
/// `--data-dir`: a following flag is not a value, and an empty one is no value.
#[cfg(not(target_arch = "wasm32"))]
fn flag_path(args: &[String], flag: &str) -> Option<PathBuf> {
    let eq = format!("{flag}=");
    args.iter().enumerate().find_map(|(i, a)| {
        let v = if a == flag { args.get(i + 1).filter(|v| !v.starts_with("--"))?.as_str() } else { a.strip_prefix(eq.as_str())? };
        (!v.is_empty()).then(|| PathBuf::from(v))
    })
}

/// An environment variable's text, when it is set to something.
fn env_word(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// `settings.toml`'s graphics, from the player's folder. What is wrong with the file is noted in
/// the log, and the rest of it still applies.
#[cfg(not(target_arch = "wasm32"))]
fn load_graphics() -> vox_settings::Graphics {
    let (settings, problems) = vox_settings::Settings::load(&vox_world::files::user_dir());
    for p in problems {
        vox_world::note!("[settings] {p}");
    }
    settings.graphics
}

/// `settings.toml`'s `[display]` (window mode, frame limit, brightness), from the player's folder.
/// What is wrong with it is noted in the log; the rest still applies.
#[cfg(not(target_arch = "wasm32"))]
fn load_display() -> vox_settings::Display {
    let (display, problems) = vox_settings::Display::load(&vox_world::files::user_dir());
    for p in problems {
        vox_world::note!("[settings] {p}");
    }
    display
}

/// The far overrides to start with: the file's first, then the flags' and environment's, so that
/// the detail code (where a later pair wins) lets a flag beat the file.
fn far_with_defaults(graphics: &vox_settings::Graphics, given: Vec<String>) -> Vec<String> {
    let mut far = graphics.far_pairs();
    far.extend(given);
    far
}

/// Whether the characters are drawn bevelled: `--bevel on` says so. Off, or no value, leaves them
/// plain; any other value is logged and taken as off.
fn bevel_flag(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("off") => false,
        Some("on") => true,
        Some(other) => {
            vox_world::note!("[bevel] {other:?} is not on or off; using off");
            false
        }
    }
}

/// Whether the intro plays. `--no-intro` leaves it out; so does `VOX_NO_INTRO` set to anything but
/// nothing or `0`; `VOX_NO_INTRO=0` says outright that it plays. Otherwise the file's `intro`
/// decides, and it plays when the file says nothing.
fn intro_on(no_intro_flag: bool, env: Option<&str>, setting: Option<bool>) -> bool {
    if no_intro_flag {
        return false;
    }
    match env {
        Some("0") => true,
        Some(v) if !v.is_empty() => false,
        _ => setting.unwrap_or(true),
    }
}

/// The launch code for this start, in order: `--token`, `VOX_TOKEN`, a `vox://login` link anywhere
/// on the command line, the Steam sign-in (when asked, or Steam started the game), and the code an
/// earlier start saved. A code from `--token` or `VOX_TOKEN` is saved for the next start; a link's
/// is not, because any web page can open a link. With `nosave` (`VOX_TOKEN_NOSAVE=1`), a code from
/// `VOX_TOKEN` is not saved either: the launcher keeps its own copy. Each code is checked for its
/// expiry first (in `launch::first_good`), so an expired one is skipped and the next source is tried.
#[cfg(not(target_arch = "wasm32"))]
fn launch_token(args: &[String], flag: Option<String>, env: Option<String>, nosave: bool, directory: &str) -> Option<String> {
    let dir = vox_world::files::user_dir();
    let now = launch::now_unix();
    let mut handed = Vec::new();
    for (source, code) in [("--token", flag), ("VOX_TOKEN", env)] {
        if let Some(code) = code.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) {
            handed.push(launch::Handed { source, code, link: false });
        }
    }
    for code in args.iter().filter_map(|a| launch::parse_launch_url(a)) {
        handed.push(launch::Handed { source: "a link", code, link: true });
    }
    let mut notes = Vec::new();
    let good = launch::first_good(&handed, now, &mut notes);
    for note in &notes {
        vox_world::note!("{note}");
    }
    // the name stays out of the log: a bundle may carry this log, and the name is the player's
    if let Some((h, _)) = good {
        if h.link {
            vox_world::note!("[launch] signing in from a link");
        } else if h.source == "VOX_TOKEN" && nosave {
            vox_world::note!("[launch] signing in for this start only");
        } else {
            launch::remember(&dir, &h.code);
        }
        return Some(h.code);
    }
    steam::sign_in_if_asked(args, directory).or_else(|| launch::load_saved(&dir, now))
}

/// The sign-in token and the player's name for this start, on the desktop. Without `--witness` they
/// are the player's own (`launch_token`, and `--name`). With `--witness` the token is the witness
/// token (`witness_login`): never a saved or handed player's code, and the name the directory gives
/// (`--name` when the token came from `VOX_WITNESS_TOKEN`). A witness start that cannot sign in
/// stops with exit code 2; nothing about it is saved.
#[cfg(not(target_arch = "wasm32"))]
fn native_identity(args: &[String], arg: &dyn Fn(&str) -> Option<String>, witness: Option<&mut vox_client::witness::Runner>) -> (Option<String>, String) {
    let name = arg("--name").unwrap_or_default();
    let directory = arg("--directory").unwrap_or_else(|| DEFAULT_DIRECTORY.into());
    // player mode: a script as a normal signed-in player, never saved (`witness_login::start_player`)
    match play_login(args) {
        Ok(Some(login)) => {
            let env_password = std::env::var("VOX_PLAY_PASSWORD").ok();
            // the directory `play_login` checked, never the fallback above: the password goes only there
            return match witness_login::start_player(&login.name, env_password.as_deref(), &login.directory) {
                Ok((token, player_name)) => (Some(token), player_name),
                Err(why) => {
                    eprintln!("--play-login: {why}");
                    if let Some(runner) = witness {
                        runner.refuse(&why);
                    }
                    std::process::exit(2);
                }
            };
        }
        Ok(None) => {}
        Err(why) => {
            eprintln!("{why}");
            if let Some(runner) = witness {
                runner.refuse(&why);
            }
            std::process::exit(2);
        }
    }
    if !args.iter().any(|a| a == "--witness") {
        if arg("--witness-login").is_some() {
            eprintln!("--witness-login needs --witness");
            std::process::exit(2);
        }
        let nosave = launch::nosave(std::env::var("VOX_TOKEN_NOSAVE").ok().as_deref());
        let token = launch_token(args, arg("--token"), std::env::var("VOX_TOKEN").ok(), nosave, &directory);
        return (token, name);
    }
    let env_token = std::env::var("VOX_WITNESS_TOKEN").ok();
    let env_password = std::env::var("VOX_WITNESS_PASSWORD").ok();
    match witness_login::start(env_token.as_deref(), arg("--witness-login").as_deref(), env_password.as_deref(), arg("--directory").is_some(), &directory) {
        Ok(Some((token, witness_name))) => (Some(token), witness_name.unwrap_or(name)),
        Ok(None) => {
            // a guest is not a witness unless the world lists the name (witness.md section 5); say so
            eprintln!("--witness: no --directory and no VOX_WITNESS_TOKEN, so joining as a guest named by --name");
            (None, name)
        }
        Err(why) => {
            eprintln!("--witness: {why}");
            // the log names the refusal too: it was opened before the sign-in
            if let Some(runner) = witness {
                runner.refuse(&why);
            }
            std::process::exit(2);
        }
    }
}

/// What `--play-login` asks for: the account's name and the directory to sign in to.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, PartialEq, Eq)]
struct PlayLogin {
    name: String,
    /// the address given to `--directory` in either form (`--directory X` or `--directory=X`): the
    /// only place the password is sent
    directory: String,
}

/// The `--play-login` (player mode) of this start, or `None` without the flag. The flag needs a
/// name, a `--directory` to sign in to and a `--script` to run, and cannot be used with `--witness`:
/// each is an error, so a start never mixes the two sign-ins or signs in with nothing to run.
#[cfg(not(target_arch = "wasm32"))]
fn play_login(args: &[String]) -> Result<Option<PlayLogin>, String> {
    if !args.iter().any(|a| a == "--play-login" || a.starts_with("--play-login=")) {
        return Ok(None);
    }
    if args.iter().any(|a| a == "--witness") {
        return Err("--play-login and --witness cannot be used together: a script runs as a player or as a witness".into());
    }
    let Some(name) = flag_path(args, "--play-login") else {
        return Err("--play-login needs a name: --play-login <name>".into());
    };
    let Some(directory) = flag_path(args, "--directory") else {
        return Err("--play-login needs --directory <address> to sign in to".into());
    };
    if flag_path(args, "--script").is_none() {
        return Err("--play-login needs --script <file>: player mode is for running a script".into());
    }
    Ok(Some(PlayLogin { name: name.to_string_lossy().into_owned(), directory: directory.to_string_lossy().into_owned() }))
}

/// The witness runner for `--witness --script <file> --out <dir>` (docs/design/witness.md section 5),
/// or `None` when no `--script` is given. A script that does not read or parse, or a folder that
/// cannot be made, stops the start with exit code 2 before anything connects; the log says why when
/// its folder exists.
#[cfg(not(target_arch = "wasm32"))]
fn witness_runner(args: &[String]) -> Option<vox_client::witness::Runner> {
    let given = args.iter().any(|a| a == "--script" || a.starts_with("--script="));
    if !given {
        if args.iter().any(|a| a == "--out" || a.starts_with("--out=")) {
            eprintln!("--out needs --script: --script <file.witness> --out <dir>");
            std::process::exit(2);
        }
        return None;
    }
    let Some(script) = flag_path(args, "--script") else {
        // as --support-bundle: a bare flag is a mistake, not a request to start the game
        eprintln!("--script needs a file: --script <file.witness>");
        std::process::exit(2);
    };
    if !args.iter().any(|a| a == "--witness") && !args.iter().any(|a| a == "--play-login" || a.starts_with("--play-login=")) {
        eprintln!("--script needs --witness, or --play-login <name> to run as a player");
        std::process::exit(2);
    }
    let out = flag_path(args, "--out").unwrap_or_else(|| PathBuf::from("witness-out"));
    match vox_client::witness::Runner::open(&script, &out) {
        Ok(runner) => Some(runner),
        Err(why) => {
            eprintln!("--witness: {why}");
            std::process::exit(i32::from(vox_client::witness::exit_code(&vox_client::witness::Verdict::Error(why))));
        }
    }
}

/// The far-field overrides as `key=value` pairs: `--far-<key>` on the command line, else the
/// `VOX_FAR_<KEY>` environment variable.
fn far_overrides(args: &[String]) -> Vec<String> {
    vox_world::detail::OVERRIDE_KEYS
        .iter()
        .filter_map(|key| {
            let flag = format!("--far-{key}");
            let inline = format!("{flag}=");
            let from_args = args.iter().enumerate().find_map(|(i, a)| {
                if a.as_str() == flag {
                    // a following flag is not this flag's value
                    args.get(i + 1).filter(|v| !v.starts_with("--")).cloned()
                } else {
                    a.strip_prefix(inline.as_str()).map(String::from)
                }
            });
            let value = from_args.or_else(|| std::env::var(format!("VOX_FAR_{}", key.to_ascii_uppercase())).ok().filter(|v| !v.trim().is_empty()))?;
            Some(format!("{key}={value}"))
        })
        .collect()
}

/// The folders given as `--pack <dir>` or `--pack=<dir>`, in order. A following flag is not a value.
#[cfg(not(target_arch = "wasm32"))]
fn pack_args(args: &[String]) -> Vec<String> {
    let mut dirs = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "--pack" {
            if let Some(v) = args.get(i + 1).filter(|v| !v.starts_with("--")) {
                dirs.push(v.clone());
            }
        } else if let Some(v) = a.strip_prefix("--pack=").filter(|v| !v.is_empty()) {
            dirs.push(v.to_string());
        }
    }
    dirs
}

/// The resource packs to put over `assets/`, in the order given. A folder that fails any check is
/// skipped with a note naming it and why; the game starts either way.
#[cfg(not(target_arch = "wasm32"))]
fn load_packs(dirs: &[String], root: &std::path::Path) -> Vec<vox_world::files::PackOverlay> {
    let mut packs = Vec::new();
    for d in dirs {
        match load_pack(std::path::Path::new(d), root) {
            Ok(p) => packs.push(p),
            Err(why) => vox_world::note!("[pack] {d}: left out: {why}"),
        }
    }
    packs
}

/// The worn items, characters and emotes of the packs given as `--pack` (schema 2, ADR 0022): their
/// files are served under `lookpack/<hash>/` and their ids are known to `vox_world::looks`. A pack
/// that fails any check is skipped with a note; the game starts either way.
#[cfg(not(target_arch = "wasm32"))]
fn load_look_packs(dirs: &[String]) {
    let (mut files, mut installed) = (Vec::new(), Vec::new());
    for d in dirs {
        match load_look(std::path::Path::new(d)) {
            Ok(Some((f, i))) => {
                files.push(f);
                installed.push(i);
            }
            Ok(None) => {}
            Err(why) => vox_world::note!("[pack] {d}: look parts left out: {why}"),
        }
    }
    vox_world::files::set_look_packs(files);
    vox_world::looks::set_installed(installed);
}

#[cfg(not(target_arch = "wasm32"))]
fn load_look(dir: &std::path::Path) -> Result<Option<(vox_world::files::LookPackFiles, vox_world::looks::InstalledPack)>, String> {
    use vox_dist::pack::{CHARACTERS_JSON, EMOTES_JSON, LookPart, Part, WARDROBE_JSON, check_dir, part_of};
    let bytes = std::fs::read(dir.join("pack.json")).map_err(|e| format!("can't read pack.json: {e}"))?;
    let (m, hash) = vox_dist::pack::PackManifest::parse(&bytes).map_err(|e| e.to_string())?;
    let wears = |p: &str| matches!(part_of(p), Some(Part::Look(LookPart::Wardrobe | LookPart::Characters | LookPart::Emotes)));
    if m.schema != 2 || !m.files.iter().any(|f| wears(&f.path)) {
        return Ok(None);
    }
    if !m.supports(vox_core::wire::PROTOCOL) {
        return Err(format!("{:?} is not for protocol {}", m.id, vox_core::wire::PROTOCOL));
    }
    check_dir(dir, &m).map_err(|e| e.to_string())?;
    let has = |p: &str| m.files.iter().any(|f| f.path == p);
    let read = |p: &str| std::fs::read(dir.join(p)).map_err(|e| format!("{p}: {e}"));
    let mut pack = vox_world::looks::InstalledPack { id: m.id.clone(), hash: hash.clone(), ..Default::default() };
    if has(WARDROBE_JSON) {
        pack.items = vox_dist::look::parse_wardrobe(&read(WARDROBE_JSON)?).map_err(|e| e.to_string())?.into_iter().map(|i| (i.id.clone(), i)).collect();
    }
    if has(CHARACTERS_JSON) {
        pack.characters = vox_dist::look::parse_characters(&read(CHARACTERS_JSON)?).map_err(|e| e.to_string())?.into_iter().map(|c| (c.id.clone(), c)).collect();
    }
    if has(EMOTES_JSON) {
        pack.emotes = vox_dist::look::parse_emotes(&read(EMOTES_JSON)?).map_err(|e| e.to_string())?;
    }
    let files = m.files.iter().filter(|f| f.path.ends_with(".glb")).map(|f| f.path.clone()).collect();
    vox_world::note!("[pack] {} {}: {} worn items, {} characters, {} emotes", m.id, m.version, pack.items.len(), pack.characters.len(), pack.emotes.len());
    Ok(Some((vox_world::files::LookPackFiles { hash, dir: dir.to_path_buf(), files }, pack)))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_pack(dir: &std::path::Path, root: &std::path::Path) -> Result<vox_world::files::PackOverlay, String> {
    use vox_dist::pack::{PackKind, PackManifest, asset_path, check_dir};
    let bytes = std::fs::read(dir.join("pack.json")).map_err(|e| format!("can't read pack.json: {e}"))?;
    let (m, _name) = PackManifest::parse(&bytes).map_err(|e| e.to_string())?;
    if !m.has_look_parts() || (m.schema == 1 && m.kind != PackKind::Resource) {
        return Err(format!("{:?} is not a resource pack", m.id));
    }
    if !m.supports(vox_core::wire::PROTOCOL) {
        return Err(format!("{:?} is not for protocol {}", m.id, vox_core::wire::PROTOCOL));
    }
    check_dir(dir, &m).map_err(|e| e.to_string())?;
    // check_dir reads only a tile's PNG header. A tile with a good header and a broken body would
    // pass it, and the loader reads a pack's tiles over the base's, so one such file would leave
    // the world's blocks without their atlas. Decode every listed tile here, as the loader will.
    for f in m.files.iter().filter(|f| f.path.starts_with("blocks/tiles/") || f.path.starts_with("look/tiles/")) {
        let bytes = std::fs::read(dir.join(&f.path)).map_err(|e| format!("{}: can't read: {e}", f.path))?;
        if !tile_decodes(&bytes) {
            return Err(format!("{} doesn't decode", f.path));
        }
    }
    // only what the base ships can be replaced, and only the kinds of file a resource pack may name
    // (the manifest check already holds to that; this keeps the reader safe on its own)
    let assets = root.join("assets");
    let mut files = std::collections::HashSet::new();
    let mut alias = std::collections::HashMap::new();
    for f in &m.files {
        // a schema 2 pack's world parts are the world's to load, never laid over assets/
        if m.schema == 2 && !f.path.starts_with("look/") {
            continue;
        }
        // a schema 2 pack keeps its tiles, sounds and fonts under look/; they replace the same file of the base
        match asset_path(&f.path) {
            Some(target) if assets.join(&target).is_file() => {
                if target != f.path {
                    alias.insert(target.clone(), f.path.clone());
                }
                files.insert(target);
            }
            // worn items, characters and emotes are read by `load_look`, not laid over assets/
            _ if m.schema == 2 && f.path.starts_with("look/") => {}
            _ => vox_world::note!("[pack] {}: {} is not a file the game ships, ignored", m.id, f.path),
        }
    }
    vox_world::note!("[pack] {} {}: {} files over the game's", m.id, m.version, files.len());
    Ok(vox_world::files::PackOverlay { dir: dir.to_path_buf(), files, alias })
}

/// Whether a block tile's PNG decodes. It is read with the same transforms as `blocks.rs`'s
/// `read_png`, so a file that passes here is one the loader can take.
#[cfg(not(target_arch = "wasm32"))]
fn tile_decodes(bytes: &[u8]) -> bool {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let Ok(mut r) = d.read_info() else {
        return false;
    };
    let Some(size) = r.output_buffer_size() else {
        return false;
    };
    let mut buf = vec![0; size];
    r.next_frame(&mut buf).is_ok()
}

/// The folder holding data/ and assets/: here, or above the executable. The browser has no disk,
/// so there it is the working folder, as the search would find it anyway.
fn find_root() -> PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    {
        vox_world::files::find_root(|p| p.join("data/blocks.json").exists() && p.join("assets").is_dir(), 4)
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(target_arch = "wasm32")]
    PathBuf::from(".")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn flag_value_reads_both_forms_and_no_empty_value() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let args = a(&["--world", "ws://h/ws", "--directory=http://127.0.0.1:7700"]);
        assert_eq!(super::flag_value(&args, "--world").as_deref(), Some("ws://h/ws"));
        assert_eq!(super::flag_value(&args, "--directory").as_deref(), Some("http://127.0.0.1:7700"));
        // a value may hold '=' itself
        let args = a(&["--world=ws://h/ws?a=b"]);
        assert_eq!(super::flag_value(&args, "--world").as_deref(), Some("ws://h/ws?a=b"));
        // a flag that only begins with another's name is not that flag
        let args = a(&["--worlds=x", "--world-name", "y"]);
        assert_eq!(super::flag_value(&args, "--world"), None);
        // an empty `=` and a bare trailing flag are no value
        assert_eq!(super::flag_value(&a(&["--directory="]), "--directory"), None);
        assert_eq!(super::flag_value(&a(&["--directory"]), "--directory"), None);
    }

    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_bevel_is_off_unless_asked() {
        assert!(!bevel_flag(None));
        assert!(!bevel_flag(Some("off")));
        assert!(bevel_flag(Some("on")));
        assert!(bevel_flag(Some(" ON ")));
        assert!(!bevel_flag(Some("yes")));
    }

    fn login(name: &str, directory: &str) -> Option<PlayLogin> {
        Some(PlayLogin { name: name.into(), directory: directory.into() })
    }

    #[test]
    fn witness_flags_player_mode_needs_a_name_a_directory_and_a_script() {
        let ok = args(&["vox-client", "--play-login", "Sam", "--directory", "http://127.0.0.1:7700", "--script", "a.witness"]);
        assert_eq!(play_login(&ok), Ok(login("Sam", "http://127.0.0.1:7700")));
        assert!(play_login(&args(&["vox-client", "--play-login", "Sam", "--script", "a.witness"])).unwrap_err().contains("--directory"));
        assert!(play_login(&args(&["vox-client", "--play-login", "--directory", "http://127.0.0.1:7700", "--script", "a.witness"])).unwrap_err().contains("needs a name"));
        assert!(play_login(&args(&["vox-client", "--play-login"])).is_err());
    }

    #[test]
    fn witness_flags_player_mode_without_a_script_is_refused() {
        let no_script = args(&["vox-client", "--play-login", "Sam", "--directory", "http://127.0.0.1:7700"]);
        assert!(play_login(&no_script).unwrap_err().contains("--script"));
        // a bare `--script` is no script
        let bare = args(&["vox-client", "--play-login", "Sam", "--directory", "http://127.0.0.1:7700", "--script"]);
        assert!(play_login(&bare).is_err());
    }

    #[test]
    fn witness_flags_player_mode_signs_in_to_the_directory_given_in_either_form() {
        for dir_flags in [&["--directory", "http://127.0.0.1:7700"][..], &["--directory=http://127.0.0.1:7700"][..]] {
            let mut a = vec!["vox-client", "--play-login=Sam", "--script=a.witness"];
            a.extend_from_slice(dir_flags);
            let found = play_login(&args(&a)).unwrap().expect("player mode");
            assert_eq!(found, PlayLogin { name: "Sam".into(), directory: "http://127.0.0.1:7700".into() }, "{a:?}");
            // the address the sign-in would post to, built as `start_player` builds it: the given directory, not vox.fail
            let base = witness_login::directory_base(&found.directory).unwrap();
            assert_ne!(found.directory, DEFAULT_DIRECTORY);
            assert_eq!(base, "http://127.0.0.1:7700");
        }
    }

    #[test]
    fn witness_flags_player_mode_and_witness_mode_do_not_mix() {
        let both = args(&["vox-client", "--witness", "--play-login", "Sam", "--directory", "http://127.0.0.1:7700", "--script", "a.witness"]);
        assert!(play_login(&both).unwrap_err().contains("cannot be used together"));
    }

    #[test]
    fn witness_flags_no_play_login_is_the_old_behaviour() {
        assert_eq!(play_login(&args(&["vox-client", "--witness", "--script", "a.witness"])), Ok(None));
        assert_eq!(play_login(&args(&["vox-client"])), Ok(None));
    }

    #[test]
    fn pack_args_are_collected_in_order() {
        let a = args(&["vox-client", "--pack", "one", "--name", "Sam", "--pack=two", "--pack", "three"]);
        assert_eq!(pack_args(&a), ["one", "two", "three"]);
    }

    #[test]
    fn pack_args_skip_a_missing_value() {
        assert!(pack_args(&args(&["vox-client", "--pack"])).is_empty());
        assert!(pack_args(&args(&["vox-client", "--pack", "--watch"])).is_empty());
        assert!(pack_args(&args(&["vox-client", "--pack="])).is_empty());
    }

    #[test]
    fn data_dir_is_read_from_either_form() {
        assert_eq!(data_dir_arg(&args(&["vox-client", "--data-dir", "/a/b"])), Some(PathBuf::from("/a/b")));
        assert_eq!(data_dir_arg(&args(&["vox-client", "--name", "Sam", "--data-dir=/c"])), Some(PathBuf::from("/c")));
        assert_eq!(data_dir_arg(&args(&["vox-client", "--data-dir"])), None);
        assert_eq!(data_dir_arg(&args(&["vox-client", "--data-dir", "--watch"])), None);
        assert_eq!(data_dir_arg(&args(&["vox-client", "--data-dir="])), None);
        assert_eq!(data_dir_arg(&args(&["vox-client"])), None);
    }

    #[test]
    fn the_support_bundle_path_is_read_from_either_form() {
        assert_eq!(flag_path(&args(&["vox-client", "--support-bundle", "/tmp/a.zip"]), "--support-bundle"), Some(PathBuf::from("/tmp/a.zip")));
        assert_eq!(flag_path(&args(&["vox-client", "--support-bundle=b.zip"]), "--support-bundle"), Some(PathBuf::from("b.zip")));
        assert_eq!(flag_path(&args(&["vox-client", "--support-bundle", "--watch"]), "--support-bundle"), None);
        assert_eq!(flag_path(&args(&["vox-client"]), "--support-bundle"), None);
    }

    #[test]
    fn the_intro_follows_the_flag_then_the_environment_then_the_file() {
        assert!(intro_on(false, None, None));
        assert!(!intro_on(false, None, Some(false)));
        assert!(intro_on(false, None, Some(true)));
        assert!(!intro_on(true, None, Some(true)), "the flag beats the file");
        assert!(!intro_on(false, Some("1"), Some(true)), "the variable beats the file");
        assert!(intro_on(false, Some("0"), Some(false)), "VOX_NO_INTRO=0 says outright that it plays");
        assert!(!intro_on(false, Some(""), Some(false)), "an empty variable says nothing");
        assert!(intro_on(false, Some(""), None));
    }

    #[test]
    fn the_files_far_settings_come_first_so_a_flag_wins() {
        let (settings, _) = vox_settings::Settings::parse("[graphics.far]\nmarch = \"0\"\nview_m = 96\n");
        let far = far_with_defaults(&settings.graphics, vec!["march=1".into()]);
        assert_eq!(far, ["march=0", "view_m=96", "march=1"]);
        let (d, problems) = vox_world::detail::Profile::Desktop.detail().with_overrides(&far);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(d.march, "the later march=1 won");
        assert_eq!(d.view_m, 96.0);
    }

    #[test]
    fn a_bad_pack_folder_is_left_out() {
        let none = std::env::temp_dir().join("vox-client-no-such-pack");
        let packs = load_packs(&[none.to_string_lossy().into_owned()], &find_root());
        assert!(packs.is_empty());
    }

    /// A scratch folder, emptied first.
    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vox-client-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A 128 by 128 RGBA PNG. With `corrupt_body`, its header and IHDR stay and the rest is junk.
    fn tile_png(corrupt_body: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 128, 128);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&vec![0x40; 128 * 128 * 4]).unwrap();
        drop(w);
        if corrupt_body {
            // 8 signature bytes and the 25-byte IHDR chunk, then junk where the image data was
            out.truncate(33);
            out.extend(std::iter::repeat_n(0xa5, 512));
        }
        out
    }

    /// A resource pack folder holding one tile, and its root with the base's tile of that name.
    fn tile_pack(tag: &str, tile: &[u8]) -> (PathBuf, PathBuf) {
        let base = scratch(&format!("{tag}-root"));
        std::fs::create_dir_all(base.join("assets/blocks/tiles")).unwrap();
        std::fs::write(base.join("assets/blocks/tiles/rock.png"), tile).unwrap();
        let pack = scratch(&format!("{tag}-pack"));
        std::fs::create_dir_all(pack.join("blocks/tiles")).unwrap();
        std::fs::write(pack.join("blocks/tiles/rock.png"), tile).unwrap();
        let text = format!(
            r#"{{"schema":1,"id":"test-pack","version":"1","kind":"resource","name":"Test","protocol":{{"min":{p},"max":{p}}},"files":[{{"path":"blocks/tiles/rock.png","sha256":"{h}","size":{n}}}]}}"#,
            p = vox_core::wire::PROTOCOL,
            h = vox_dist::sha256_hex(tile),
            n = tile.len(),
        );
        std::fs::write(pack.join("pack.json"), text).unwrap();
        (pack, base)
    }

    #[test]
    fn a_tile_with_a_corrupt_body_leaves_the_pack_out() {
        // the header passes check_dir, so only the decode catches it
        let (pack, base) = tile_pack("corrupt", &tile_png(true));
        let Err(why) = load_pack(&pack, &base) else {
            panic!("a pack with a corrupt tile must be left out");
        };
        assert!(why.contains("blocks/tiles/rock.png doesn't decode"), "{why}");
        let _ = std::fs::remove_dir_all(&pack);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_pack_with_good_tiles_loads() {
        let (pack, base) = tile_pack("good", &tile_png(false));
        assert!(load_pack(&pack, &base).is_ok());
        let _ = std::fs::remove_dir_all(&pack);
        let _ = std::fs::remove_dir_all(&base);
    }
}
