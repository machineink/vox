//! Installing the AppImage into the player's home, for SteamOS outside Steam
//! (docs/design/launcher-v2.md, "SteamOS, from the AppImage"). The copy goes to
//! `~/Applications/vox-launcher.AppImage`; a desktop entry and an icon go under `~/.local/share`,
//! and `vox://` is registered for the user with `xdg-mime`. Every file written is recorded in
//! `install.json` in the launcher's data folder, and Remove deletes only those files. Nothing
//! outside the home folder is written. The functions take the home and data folders as
//! arguments, so the tests run on a temporary home.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The app id: the desktop entry's file name and the icon's file name (reverse DNS, as the
/// desktop entry spec asks for a name that cannot clash).
pub const APP_ID: &str = "fail.vox.launcher";
const RECORD: &str = "install.json";
/// The launcher's 256 by 256 icon, the hicolor size the entry's icon is installed at.
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

/// What `install.json` holds: the files this install wrote, and whether it asked `xdg-mime`
/// to register `vox://`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub schema: u32,
    pub files: Vec<PathBuf>,
    pub mime: bool,
}

/// What the page shows: whether this copy can install itself, whether it is installed, and
/// where the copy goes.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub available: bool,
    pub installed: bool,
    pub image: String,
}

impl State {
    /// The answer when this copy is not an AppImage: nothing to install, nothing to show.
    pub fn unavailable() -> Self {
        State {
            available: false,
            installed: false,
            image: String::new(),
        }
    }
}

/// The answer to an install. `Exists` means a different file is already at the install path and
/// the player has not agreed to replace it; nothing was written.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Installed,
    Exists,
}

/// The home folder, from `$HOME`.
pub fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "HOME is not set".to_string())
}

/// The AppImage this process runs from: `$APPIMAGE`, which the AppImage runtime sets. Only on
/// Linux; other systems have no AppImage.
pub fn appimage_source() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn image_path(home: &Path) -> PathBuf {
    home.join("Applications").join("vox-launcher.AppImage")
}

pub fn desktop_path(home: &Path) -> PathBuf {
    home.join(".local/share/applications")
        .join(format!("{APP_ID}.desktop"))
}

pub fn icon_path(home: &Path) -> PathBuf {
    home.join(".local/share/icons/hicolor/256x256/apps")
        .join(format!("{APP_ID}.png"))
}

pub fn mimeapps_path(home: &Path) -> PathBuf {
    home.join(".config/mimeapps.list")
}

/// The files an install writes and Remove may delete. A record is data on disk, so a path in it
/// is deleted only when it is one of these.
fn owned_files(home: &Path) -> Vec<PathBuf> {
    vec![image_path(home), desktop_path(home), icon_path(home)]
}

/// The AppImage runtime's flag for a machine with no FUSE: the image unpacks itself and runs.
pub const EXTRACT_AND_RUN: &str = "--appimage-extract-and-run";

/// Whether this launcher was started with `--appimage-extract-and-run`, as the flag or as the
/// runtime's `APPIMAGE_EXTRACT_AND_RUN` variable. The desktop entry then carries the flag, since a
/// copy that needed it to start needs it from the menu too.
pub fn started_extracting() -> bool {
    extracting(
        std::env::args_os().skip(1),
        std::env::var_os("APPIMAGE_EXTRACT_AND_RUN"),
    )
}

fn extracting(mut args: impl Iterator<Item = std::ffi::OsString>, var: Option<std::ffi::OsString>) -> bool {
    var.is_some_and(|v| !v.is_empty()) || args.any(|a| a == EXTRACT_AND_RUN)
}

/// The `Exec=` line: the installed copy's path, quoted, the runtime's extract flag when the copy
/// was started with it, and the link as its argument (`%u`). A path with a character the quoted
/// form cannot hold is refused rather than escaped: a home folder with one of these is rare, and
/// the refusal says why.
pub fn exec_line(image: &Path, extract_and_run: bool) -> Result<String, String> {
    let text = image
        .to_str()
        .ok_or_else(|| "the AppImage's path is not text".to_string())?;
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '`' | '$' | '\\' | '%'))
    {
        return Err(format!(
            "the AppImage's path has a character a desktop entry cannot hold: {text}"
        ));
    }
    let flag = if extract_and_run { format!(" {EXTRACT_AND_RUN}") } else { String::new() };
    Ok(format!("Exec=\"{text}\"{flag} %u"))
}

/// The desktop entry that starts the installed copy and takes `vox://` links.
pub fn desktop_entry(home: &Path, extract_and_run: bool) -> Result<String, String> {
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Vox Launcher\n\
         Comment=Installs and starts the Vox desktop client, and keeps it up to date.\n\
         {exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Game;\n\
         MimeType=x-scheme-handler/vox;\n",
        exec = exec_line(&image_path(home), extract_and_run)?,
        icon = icon_path(home).display(),
    ))
}

/// Registers the launcher as the user's `vox://` handler: `xdg-mime default`, run with the
/// AppImage's own library path removed, so the system's tool loads the system's libraries.
pub fn register_scheme() -> Result<(), String> {
    let status = std::process::Command::new("xdg-mime")
        .args([
            "default",
            &format!("{APP_ID}.desktop"),
            "x-scheme-handler/vox",
        ])
        .env_remove("LD_LIBRARY_PATH")
        .status()
        .map_err(|e| format!("xdg-mime: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("xdg-mime exited with {status}"))
    }
}

/// `xdg-open` for a link, for the cases where the launcher's own library path would reach it: an
/// AppImage (its `LD_LIBRARY_PATH` is taken out, as `register_scheme` does) and the Steam depot's
/// wrapper (its settings are put back, `steam_mode::restore_with`). `None` when neither applies:
/// the opener plugin then does the work. `env` is the launcher's environment.
pub fn open_command(url: &str, env: &[(std::ffi::OsString, std::ffi::OsString)]) -> Option<std::process::Command> {
    let appimage = env.iter().any(|(k, v)| k == "APPIMAGE" && !v.is_empty());
    let wrapped = env.iter().any(|(k, _)| k == "VOX_ORIG_LD_LIBRARY_PATH");
    if !appimage && !wrapped {
        return None;
    }
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url);
    crate::steam_mode::restore_with(&mut cmd, env);
    if appimage {
        cmd.env_remove("LD_LIBRARY_PATH");
        outside_appdir(&mut cmd, env);
    }
    Some(cmd)
}

/// Takes the AppImage's own folder out of every variable that points into it, so `xdg-open` and the
/// browser it starts see the system as it is. The AppImage's runner and GTK hook point `PATH`,
/// `XDG_DATA_DIRS`, `GTK_PATH`, `GIO_MODULE_DIR`, `GDK_PIXBUF_MODULE_FILE` and others at the
/// mounted image: left in, `PATH` finds the image's own `xdg-open` (built for Ubuntu 22.04) before
/// SteamOS's, and a browser started from it (Firefox's Flatpak, on SteamOS) is given GTK and
/// pixbuf settings for files it cannot load. A list variable keeps its other entries (so
/// `XDG_DATA_DIRS` keeps the Flatpak exports that name the default browser); one left empty is
/// unset. `APPDIR` is where the runner mounted the image; without it (or with `/`) nothing changes.
fn outside_appdir(cmd: &mut std::process::Command, env: &[(std::ffi::OsString, std::ffi::OsString)]) {
    let Some(appdir) = env
        .iter()
        .find(|(k, _)| k == "APPDIR")
        .and_then(|(_, v)| v.to_str())
        .map(|v| v.trim_end_matches('/'))
        .filter(|v| !v.is_empty())
    else {
        return;
    };
    let inside = |entry: &str| entry == appdir || entry.starts_with(&format!("{appdir}/"));
    for (key, value) in env {
        let Some(value) = value.to_str() else { continue };
        if key == "APPDIR" || key == "LD_LIBRARY_PATH" || !value.split(':').any(inside) {
            continue;
        }
        let kept: Vec<&str> = value.split(':').filter(|e| !e.is_empty() && !inside(e)).collect();
        if kept.is_empty() {
            cmd.env_remove(key);
        } else {
            cmd.env(key, kept.join(":"));
        }
    }
}

fn record_path(data: &Path) -> PathBuf {
    data.join(RECORD)
}

/// The record, or None when there is none. A record that does not read is an error, so Remove
/// does not pretend nothing was installed.
fn read_record(data: &Path) -> Result<Option<Record>, String> {
    match std::fs::read(record_path(data)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("install.json does not parse: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("install.json: {e}")),
    }
}

/// Writes a file through a `.part` file and a rename, so a crash leaves the old file or the new
/// one, never half of one.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let part = part_of(path);
    let result = std::fs::write(&part, bytes)
        .map_err(|e| format!("{}: {e}", part.display()))
        .and_then(|()| {
            std::fs::rename(&part, path).map_err(|e| format!("{}: {e}", path.display()))
        });
    // A failed write leaves no half file behind, and nothing outside the record is left over.
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// The temporary file a write goes through, beside its target.
fn part_of(path: &Path) -> PathBuf {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Copies the AppImage to its install path, executable.
fn copy_image(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let part = part_of(target);
    let result = copy_to_part(source, &part).and_then(|()| {
        std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn copy_to_part(source: &Path, part: &Path) -> Result<(), String> {
    std::fs::copy(source, part).map_err(|e| format!("copy the AppImage: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(part, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", part.display()))?;
    }
    Ok(())
}

/// Installs the AppImage at `source` into `home`. If a file that is not this launcher's own
/// recorded install is at the install path and `replace` is false, nothing is written and the
/// answer is `Exists`. The copy a record names is the launcher's own, so updating it needs no
/// asking. The record is written before `register` runs, so a failed registration still leaves the
/// files on the list for Remove; that failure is returned as an error. `extract_and_run` puts the
/// runtime's flag in the desktop entry (`started_extracting`).
pub fn install(
    home: &Path,
    data: &Path,
    source: &Path,
    replace: bool,
    extract_and_run: bool,
    register: &dyn Fn() -> Result<(), String>,
) -> Result<Outcome, String> {
    let image = image_path(home);
    let same = same_file(source, &image);
    let ours = matches!(read_record(data), Ok(Some(r)) if r.files.contains(&image));
    if !same && image.exists() && !replace && !ours {
        return Ok(Outcome::Exists);
    }
    if !same {
        copy_image(source, &image)?;
    }
    write_atomic(
        &desktop_path(home),
        desktop_entry(home, extract_and_run)?.as_bytes(),
    )?;
    write_atomic(&icon_path(home), ICON)?;
    let record = Record {
        schema: 1,
        files: owned_files(home),
        mime: true,
    };
    let json = serde_json::to_vec_pretty(&record).map_err(|e| format!("install.json: {e}"))?;
    write_atomic(&record_path(data), &json)?;
    register().map_err(|e| format!("vox:// was not registered: {e}"))?;
    Ok(Outcome::Installed)
}

/// Removes what the record names: the files this install wrote, and our `vox://` line in
/// `mimeapps.list` (the rest of that file stays). Anything else in the record is left alone. The
/// record goes last, so a failure part way can be run again.
pub fn remove(home: &Path, data: &Path) -> Result<(), String> {
    let Some(record) = read_record(data)? else {
        return Ok(());
    };
    let owned = owned_files(home);
    for file in &record.files {
        if !owned.contains(file) {
            continue;
        }
        match std::fs::remove_file(file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", file.display())),
        }
    }
    if record.mime {
        strip_mime_line(&mimeapps_path(home))?;
    }
    match std::fs::remove_file(record_path(data)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("install.json: {e}")),
    }
}

/// Our desktop entry's file name, as `mimeapps.list` lists it.
const DESKTOP_NAME: &str = "fail.vox.launcher.desktop";
/// The key `xdg-mime default` writes for the vox scheme.
const MIME_KEY: &str = "x-scheme-handler/vox";

/// A `mimeapps.list` line without our entry: `None` when the line is not about `vox://` or does
/// not list us (it stays as it is), `Some(None)` when ours was the only entry (the line goes), and
/// `Some(Some(line))` when others remain (KDE writes `vox=a.desktop;fail.vox.launcher.desktop;`
/// under `[Added Associations]`, and our entry goes from the list).
fn without_our_entry(line: &str) -> Option<Option<String>> {
    let (key, value) = line.trim().split_once('=')?;
    if key.trim() != MIME_KEY {
        return None;
    }
    let entries: Vec<&str> = value.split(';').map(str::trim).filter(|e| !e.is_empty()).collect();
    if !entries.contains(&DESKTOP_NAME) {
        return None;
    }
    let rest: Vec<&str> = entries.into_iter().filter(|e| *e != DESKTOP_NAME).collect();
    if rest.is_empty() {
        return Some(None);
    }
    // the list keeps its closing `;` when it had one
    let end = if value.trim_end().ends_with(';') { ";" } else { "" };
    Some(Some(format!("{MIME_KEY}={}{end}", rest.join(";"))))
}

/// Takes our entry out of `mimeapps.list`, and nothing else: the `vox://` lines that list us, in
/// any section, lose our entry (and go when it was the only one). The other lines stay.
fn strip_mime_line(path: &Path) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if !text.lines().any(|line| without_our_entry(line).is_some()) {
        return Ok(());
    }
    let kept: String = text
        .lines()
        .filter_map(|line| match without_our_entry(line) {
            None => Some(line.to_string()),
            Some(rest) => rest,
        })
        .map(|line| format!("{line}\n"))
        .collect();
    write_atomic(path, kept.as_bytes())
}

/// What the page needs: whether this copy is an AppImage, whether an install is recorded, and
/// where the copy goes. A record that does not read counts as not installed here; Remove
/// reports it.
pub fn state(home: &Path, data: &Path, source: Option<&Path>) -> State {
    State {
        available: source.is_some(),
        installed: matches!(read_record(data), Ok(Some(_))),
        image: image_path(home).display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder under the temp folder (TMPDIR), removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "vox-selfinstall-{name}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).expect("scratch folder");
            Scratch(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every file under `dir`, as full paths.
    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    /// A fake AppImage in the scratch folder: the bytes do not matter, only that it is a file.
    fn fake_image(scratch: &Scratch) -> PathBuf {
        let p = scratch
            .path()
            .join("source dir")
            .join("Vox Launcher.AppImage");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"fake AppImage bytes").unwrap();
        p
    }

    fn ok_register() -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn exec_line_quotes_the_path_and_takes_the_link() {
        let line = exec_line(Path::new("/home/a b/Applications/vox-launcher.AppImage"), false).unwrap();
        assert_eq!(
            line,
            "Exec=\"/home/a b/Applications/vox-launcher.AppImage\" %u"
        );
    }

    #[test]
    fn exec_line_refuses_characters_the_quoted_form_cannot_hold() {
        for bad in [
            "/h/a\"b", "/h/a$b", "/h/a`b", "/h/a\\b", "/h/a%b", "/h/a\nb",
        ] {
            assert!(exec_line(Path::new(bad), false).is_err(), "accepted {bad:?}");
        }
    }

    // The tests that write a desktop entry run on Linux only: on Windows a path has `\`, which
    // `exec_line` refuses, and the installer never runs there (it needs an AppImage).
    #[test]
    #[cfg(target_os = "linux")]
    fn desktop_entry_names_the_installed_copy_and_the_scheme() {
        let home = Path::new("/home/player");
        let entry = desktop_entry(home, false).unwrap();
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/home/player/Applications/vox-launcher.AppImage\" %u\n"));
        assert!(entry.contains(
            "\nIcon=/home/player/.local/share/icons/hicolor/256x256/apps/fail.vox.launcher.png\n"
        ));
        assert!(entry.contains("\nMimeType=x-scheme-handler/vox;\n"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn install_writes_only_under_the_home_and_the_data_folder() {
        let scratch = Scratch::new("writes");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&home).unwrap();
        let source = fake_image(&scratch);
        let before = files_under(scratch.path());

        let calls = std::cell::Cell::new(0);
        let register = || -> Result<(), String> {
            calls.set(calls.get() + 1);
            Ok(())
        };
        let outcome = install(&home, &data, &source, false, false, &register).unwrap();
        assert_eq!(outcome, Outcome::Installed);
        assert_eq!(calls.get(), 1);

        let image = image_path(&home);
        assert_eq!(std::fs::read(&image).unwrap(), b"fake AppImage bytes");
        assert!(desktop_path(&home).is_file());
        assert!(icon_path(&home).is_file());
        assert!(data.join("install.json").is_file());
        // nothing else was written: the new files are exactly these four, and the source is untouched
        let new: Vec<PathBuf> = files_under(scratch.path())
            .into_iter()
            .filter(|p| !before.contains(p))
            .collect();
        let mut expected = vec![
            data.join("install.json"),
            desktop_path(&home),
            icon_path(&home),
            image.clone(),
        ];
        expected.sort();
        assert_eq!(new, expected);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&image).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn install_keeps_a_different_file_at_the_install_path_unless_asked() {
        let scratch = Scratch::new("replace");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        let image = image_path(&home);
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        std::fs::write(&image, b"an older launcher").unwrap();

        let refused = install(&home, &data, &source, false, false, &ok_register).unwrap();
        assert_eq!(refused, Outcome::Exists);
        assert_eq!(std::fs::read(&image).unwrap(), b"an older launcher");
        assert!(!data.join("install.json").exists());

        let replaced = install(&home, &data, &source, true, false, &ok_register).unwrap();
        assert_eq!(replaced, Outcome::Installed);
        assert_eq!(std::fs::read(&image).unwrap(), b"fake AppImage bytes");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_failed_registration_still_leaves_the_files_on_the_list() {
        let scratch = Scratch::new("mimefail");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        let failing = || Err("xdg-mime: not found".to_string());
        let err = install(&home, &data, &source, false, false, &failing).unwrap_err();
        assert!(err.contains("vox:// was not registered"), "{err}");
        assert!(state(&home, &data, Some(&source)).installed);
        remove(&home, &data).unwrap();
        assert!(!image_path(&home).exists());
        assert!(!desktop_path(&home).exists());
        assert!(!icon_path(&home).exists());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn remove_deletes_only_the_recorded_files() {
        let scratch = Scratch::new("remove");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        install(&home, &data, &source, false, false, &ok_register).unwrap();

        // the player's own files beside ours
        let other_image = home.join("Applications").join("other.AppImage");
        let bashrc = home.join(".bashrc");
        std::fs::write(&other_image, b"someone else's").unwrap();
        std::fs::write(&bashrc, b"export X=1\n").unwrap();
        // a record that names a file this install does not write must not make us delete it
        let mut record: Record =
            serde_json::from_slice(&std::fs::read(data.join("install.json")).unwrap()).unwrap();
        record.files.push(bashrc.clone());
        std::fs::write(
            data.join("install.json"),
            serde_json::to_vec(&record).unwrap(),
        )
        .unwrap();

        remove(&home, &data).unwrap();
        assert!(!image_path(&home).exists());
        assert!(!desktop_path(&home).exists());
        assert!(!icon_path(&home).exists());
        assert!(!data.join("install.json").exists());
        assert_eq!(std::fs::read(&other_image).unwrap(), b"someone else's");
        assert_eq!(std::fs::read(&bashrc).unwrap(), b"export X=1\n");
        assert!(!state(&home, &data, None).installed);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn remove_takes_out_only_our_mime_line() {
        let scratch = Scratch::new("mime");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        // what xdg-mime would write: our line, beside the player's own
        let mimeapps = mimeapps_path(&home);
        let register = || -> Result<(), String> {
            std::fs::create_dir_all(mimeapps.parent().unwrap()).unwrap();
            std::fs::write(
                &mimeapps,
                "[Default Applications]\nx-scheme-handler/http=firefox.desktop\n\
                 x-scheme-handler/vox=fail.vox.launcher.desktop\n",
            )
            .unwrap();
            Ok(())
        };
        install(&home, &data, &source, false, false, &register).unwrap();
        remove(&home, &data).unwrap();
        assert_eq!(
            std::fs::read_to_string(&mimeapps).unwrap(),
            "[Default Applications]\nx-scheme-handler/http=firefox.desktop\n"
        );
    }


    #[test]
    fn exec_line_carries_the_extract_flag_when_asked() {
        let image = Path::new("/home/p/Applications/vox-launcher.AppImage");
        assert_eq!(
            exec_line(image, true).unwrap(),
            "Exec=\"/home/p/Applications/vox-launcher.AppImage\" --appimage-extract-and-run %u"
        );
    }

    #[test]
    fn the_extract_flag_is_seen_as_an_argument_or_as_the_runtimes_variable() {
        use std::ffi::OsString;
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>().into_iter();
        assert!(extracting(args(&["--appimage-extract-and-run"]), None));
        assert!(extracting(args(&["vox://x", "--appimage-extract-and-run"]), None));
        assert!(extracting(args(&[]), Some(OsString::from("1"))));
        assert!(!extracting(args(&["vox://x"]), None));
        assert!(!extracting(args(&[]), Some(OsString::new())));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_extract_flag_reaches_the_installed_desktop_entry() {
        let scratch = Scratch::new("extract");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        install(&home, &data, &source, false, true, &ok_register).unwrap();
        let entry = std::fs::read_to_string(desktop_path(&home)).unwrap();
        assert!(entry.contains(" --appimage-extract-and-run %u\n"), "{entry}");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_launchers_own_recorded_copy_is_updated_without_asking() {
        let scratch = Scratch::new("ours");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        install(&home, &data, &source, false, false, &ok_register).unwrap();
        // a newer copy of the launcher, started from somewhere else
        let newer = scratch.path().join("newer.AppImage");
        std::fs::write(&newer, b"a newer launcher").unwrap();
        let outcome = install(&home, &data, &newer, false, false, &ok_register).unwrap();
        assert_eq!(outcome, Outcome::Installed);
        assert_eq!(std::fs::read(image_path(&home)).unwrap(), b"a newer launcher");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn remove_takes_our_entry_out_of_kdes_lists_too() {
        let scratch = Scratch::new("kde");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let source = fake_image(&scratch);
        let mimeapps = mimeapps_path(&home);
        let register = || -> Result<(), String> {
            std::fs::create_dir_all(mimeapps.parent().unwrap()).unwrap();
            std::fs::write(
                &mimeapps,
                "[Added Associations]\nx-scheme-handler/vox=fail.vox.launcher.desktop;\n\
                 x-scheme-handler/steam=steam.desktop;\n\n\
                 [Default Applications]\nx-scheme-handler/vox=fail.vox.launcher.desktop\n",
            )
            .unwrap();
            Ok(())
        };
        install(&home, &data, &source, false, false, &register).unwrap();
        remove(&home, &data).unwrap();
        assert_eq!(
            std::fs::read_to_string(&mimeapps).unwrap(),
            "[Added Associations]\nx-scheme-handler/steam=steam.desktop;\n\n[Default Applications]\n"
        );
    }

    #[test]
    fn a_list_with_other_handlers_keeps_them() {
        assert_eq!(
            without_our_entry("x-scheme-handler/vox=other.desktop;fail.vox.launcher.desktop;"),
            Some(Some("x-scheme-handler/vox=other.desktop;".to_string()))
        );
        assert_eq!(without_our_entry("x-scheme-handler/vox=other.desktop;"), None);
        assert_eq!(without_our_entry("x-scheme-handler/http=fail.vox.launcher.desktop"), None);
        assert_eq!(without_our_entry("[Added Associations]"), None);
    }

    #[test]
    fn links_open_with_the_system_libraries() {
        use std::ffi::OsString;
        let env = |pairs: &[(&str, &str)]| -> Vec<(OsString, OsString)> {
            pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
        };
        let get = |cmd: &std::process::Command, name: &str| -> Option<Option<OsString>> {
            cmd.get_envs().find(|(k, _)| *k == name).map(|(_, v)| v.map(OsString::from))
        };
        // an AppImage: its library path is taken out
        let cmd = open_command("https://vox.fail/", &env(&[("APPIMAGE", "/h/x.AppImage"), ("LD_LIBRARY_PATH", "/tmp/.mount/usr/lib")])).unwrap();
        assert_eq!(cmd.get_program(), "xdg-open");
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["https://vox.fail/"]);
        assert_eq!(get(&cmd, "LD_LIBRARY_PATH"), Some(None));
        // the depot's wrapper: the original path is put back
        let cmd = open_command("steam://open/keyboard", &env(&[("LD_LIBRARY_PATH", "/depot/lib:/sys"), ("VOX_ORIG_LD_LIBRARY_PATH", "/sys")])).unwrap();
        assert_eq!(get(&cmd, "LD_LIBRARY_PATH"), Some(Some(OsString::from("/sys"))));
        // neither: the opener plugin's business
        assert!(open_command("https://vox.fail/", &env(&[("LD_LIBRARY_PATH", "/x")])).is_none());
    }

    #[test]
    fn links_open_without_the_appimages_own_folders() {
        use std::ffi::OsString;
        let env: Vec<(OsString, OsString)> = [
            ("APPIMAGE", "/home/deck/Applications/vox-launcher.AppImage"),
            ("APPDIR", "/tmp/.mount_voxAbc"),
            ("PATH", "/tmp/.mount_voxAbc/usr/bin:/usr/bin:/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_voxAbc/usr/share:/home/deck/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share:/usr/share"),
            ("GTK_PATH", "/tmp/.mount_voxAbc/usr/lib/gtk-3.0"),
            ("GDK_PIXBUF_MODULE_FILE", "/tmp/.mount_voxAbc/usr/lib/gdk-pixbuf-2.0/loaders.cache"),
            ("GIO_MODULE_DIR", "/tmp/.mount_voxAbcd/elsewhere"),
            ("HOME", "/home/deck"),
        ]
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
        let cmd = open_command("https://vox.fail/launcher", &env).unwrap();
        let get = |name: &str| -> Option<Option<OsString>> {
            cmd.get_envs().find(|(k, _)| *k == name).map(|(_, v)| v.map(OsString::from))
        };
        assert_eq!(get("PATH"), Some(Some("/usr/bin:/bin".into())));
        assert_eq!(
            get("XDG_DATA_DIRS"),
            Some(Some("/home/deck/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share:/usr/share".into()))
        );
        assert_eq!(get("GTK_PATH"), Some(None));
        assert_eq!(get("GDK_PIXBUF_MODULE_FILE"), Some(None));
        // a folder that only starts with the same letters is not the image's
        assert_eq!(get("GIO_MODULE_DIR"), None);
        assert_eq!(get("HOME"), None);
        assert_eq!(get("LD_LIBRARY_PATH"), Some(None));
    }

    #[test]
    fn remove_with_no_record_does_nothing() {
        let scratch = Scratch::new("none");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let other = home.join("Applications").join("vox-launcher.AppImage");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, b"not ours to remove").unwrap();
        remove(&home, &data).unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"not ours to remove");
    }

    #[test]
    fn state_reports_availability_and_the_install_place() {
        let scratch = Scratch::new("state");
        let home = scratch.path().join("home");
        let data = scratch.path().join("data");
        let s = state(&home, &data, None);
        assert!(!s.available);
        assert!(!s.installed);
        assert_eq!(s.image, image_path(&home).display().to_string());
        let source = fake_image(&scratch);
        assert!(state(&home, &data, Some(&source)).available);
    }
}
