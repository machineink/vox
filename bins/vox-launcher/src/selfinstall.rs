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
/// The line `xdg-mime default` writes into `mimeapps.list` for the vox scheme.
const MIME_LINE: &str = "x-scheme-handler/vox=fail.vox.launcher.desktop";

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

/// The `Exec=` line: the installed copy's path, quoted, and the link as its argument (`%u`).
/// A path with a character the quoted form cannot hold is refused rather than escaped: a home
/// folder with one of these is rare, and the refusal says why.
pub fn exec_line(image: &Path) -> Result<String, String> {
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
    Ok(format!("Exec=\"{text}\" %u"))
}

/// The desktop entry that starts the installed copy and takes `vox://` links.
pub fn desktop_entry(home: &Path) -> Result<String, String> {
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
        exec = exec_line(&image_path(home))?,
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

/// Installs the AppImage at `source` into `home`. If a different file is at the install path and
/// `replace` is false, nothing is written and the answer is `Exists`. The record is written
/// before `register` runs, so a failed registration still leaves the files on the list for Remove;
/// that failure is returned as an error.
pub fn install(
    home: &Path,
    data: &Path,
    source: &Path,
    replace: bool,
    register: &dyn Fn() -> Result<(), String>,
) -> Result<Outcome, String> {
    let image = image_path(home);
    let same = same_file(source, &image);
    if !same && image.exists() && !replace {
        return Ok(Outcome::Exists);
    }
    if !same {
        copy_image(source, &image)?;
    }
    write_atomic(&desktop_path(home), desktop_entry(home)?.as_bytes())?;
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

/// Takes our one line out of `mimeapps.list`, and nothing else.
fn strip_mime_line(path: &Path) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if !text.lines().any(|line| line.trim() == MIME_LINE) {
        return Ok(());
    }
    let kept: String = text
        .lines()
        .filter(|line| line.trim() != MIME_LINE)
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
        let line = exec_line(Path::new("/home/a b/Applications/vox-launcher.AppImage")).unwrap();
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
            assert!(exec_line(Path::new(bad)).is_err(), "accepted {bad:?}");
        }
    }

    // The tests that write a desktop entry run on Linux only: on Windows a path has `\`, which
    // `exec_line` refuses, and the installer never runs there (it needs an AppImage).
    #[test]
    #[cfg(target_os = "linux")]
    fn desktop_entry_names_the_installed_copy_and_the_scheme() {
        let home = Path::new("/home/player");
        let entry = desktop_entry(home).unwrap();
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
        let outcome = install(&home, &data, &source, false, &register).unwrap();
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

        let refused = install(&home, &data, &source, false, &ok_register).unwrap();
        assert_eq!(refused, Outcome::Exists);
        assert_eq!(std::fs::read(&image).unwrap(), b"an older launcher");
        assert!(!data.join("install.json").exists());

        let replaced = install(&home, &data, &source, true, &ok_register).unwrap();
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
        let err = install(&home, &data, &source, false, &failing).unwrap_err();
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
        install(&home, &data, &source, false, &ok_register).unwrap();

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
        install(&home, &data, &source, false, &register).unwrap();
        remove(&home, &data).unwrap();
        assert_eq!(
            std::fs::read_to_string(&mimeapps).unwrap(),
            "[Default Applications]\nx-scheme-handler/http=firefox.desktop\n"
        );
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
