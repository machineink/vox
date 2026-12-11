//! The device credential's second place on Linux: a file only the player can read, used when the
//! Secret Service cannot be reached.
//!
//! On SteamOS the Secret Service is KWallet, which runs in Desktop Mode only. In Game Mode
//! (gamescope) nothing answers on the session bus for it, so the keychain fails with a D-Bus error
//! and a sign-in that the browser finished could not be kept. Other Linux setups without a keyring
//! daemon (a bare window manager, some handhelds) fail the same way. There the credential goes to
//! `<data>/device-credential` with mode 0600, as Steam and browsers keep their own sign-ins when no
//! keyring is running. The keychain stays the first choice: a later sign-in that reaches it removes
//! the file.
//!
//! While the file is there it is the newest credential (it is only written when the keychain
//! refused, and removed when the keychain takes one), so it is read before the keychain. Windows and
//! macOS always have their keychain, so they never write the file.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::account::Keychain;

/// The file's name in the launcher's data folder.
pub const FILE: &str = "device-credential";

/// The longest credential the file is trusted for; the directory's are far shorter.
const CREDENTIAL_MAX: usize = 200;

/// A keychain with the file behind it.
pub struct WithFile<K> {
    keychain: K,
    file: PathBuf,
    /// Whether a refused keychain may fall back on the file: Linux only.
    fallback: bool,
}

impl<K: Keychain> WithFile<K> {
    /// The keychain, with the file in `root` behind it on Linux.
    pub fn new(keychain: K, root: &Path) -> WithFile<K> {
        WithFile::with_fallback(keychain, root, cfg!(target_os = "linux"))
    }

    fn with_fallback(keychain: K, root: &Path, fallback: bool) -> WithFile<K> {
        WithFile {
            keychain,
            file: root.join(FILE),
            fallback,
        }
    }

    /// The credential in the file: None when there is no file. A file that does not hold one
    /// credential (empty, control characters, too long) counts as none, so a damaged file reads as
    /// signed out rather than sending its bytes to the server.
    fn read_file(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(&self.file) {
            Ok(text) => {
                let text = text.trim();
                let ok = !text.is_empty()
                    && text.len() <= CREDENTIAL_MAX
                    && text.bytes().all(|b| b.is_ascii_graphic());
                Ok(ok.then(|| text.to_string()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("the saved sign-in: {e}")),
        }
    }

    /// Writes the file through a `.part` file and a rename, readable by the player only.
    fn write_file(&self, secret: &str) -> Result<(), String> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("the saved sign-in: {e}"))?;
        }
        let part = self.file.with_extension("part");
        let _ = fs::remove_file(&part);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let written = options
            .open(&part)
            .and_then(|mut f| f.write_all(secret.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&part, &self.file));
        if let Err(e) = written {
            let _ = fs::remove_file(&part);
            return Err(format!("the saved sign-in: {e}"));
        }
        Ok(())
    }

    /// Removes the file. True when there was one.
    fn remove_file(&self) -> Result<bool, String> {
        match fs::remove_file(&self.file) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("the saved sign-in: {e}")),
        }
    }
}

impl<K: Keychain> Keychain for WithFile<K> {
    fn get(&self) -> Result<Option<String>, String> {
        if let Some(secret) = self.read_file()? {
            return Ok(Some(secret));
        }
        self.keychain.get()
    }

    fn set(&self, secret: &str) -> Result<(), String> {
        match self.keychain.set(secret) {
            // The keychain has the newest one, so a file from an earlier Game Mode sign-in goes.
            Ok(()) => self.remove_file().map(|_| ()),
            Err(e) if self.fallback => self
                .write_file(secret)
                .map_err(|file| format!("{e}; and {file}")),
            Err(e) => Err(e),
        }
    }

    fn delete(&self) -> Result<(), String> {
        let had_file = self.remove_file()?;
        match self.keychain.delete() {
            Ok(()) => Ok(()),
            // The credential was in the file, and the keychain could not be reached (Game Mode):
            // the sign-out is done here. A stale keychain entry from Desktop Mode is refused by the
            // server on its next use and forgotten then.
            Err(_) if had_file => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A keychain that works, or fails every call as KWallet does in Game Mode.
    #[derive(Default)]
    struct Fake {
        kept: Mutex<Option<String>>,
        down: Mutex<bool>,
    }

    impl Fake {
        fn down(&self, down: bool) {
            *lock(&self.down) = down;
        }
        fn check(&self) -> Result<(), String> {
            if *lock(&self.down) {
                Err("the system keychain: DBus error: no such service".into())
            } else {
                Ok(())
            }
        }
    }

    impl Keychain for &Fake {
        fn get(&self) -> Result<Option<String>, String> {
            self.check()?;
            Ok(lock(&self.kept).clone())
        }
        fn set(&self, secret: &str) -> Result<(), String> {
            self.check()?;
            *lock(&self.kept) = Some(secret.to_string());
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            self.check()?;
            *lock(&self.kept) = None;
            Ok(())
        }
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let mut bytes = [0u8; 8];
            getrandom::fill(&mut bytes).unwrap();
            let tag: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let dir = std::env::temp_dir().join(format!("vox-credfile-{name}-{tag}"));
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_working_keychain_is_used_and_no_file_is_written() {
        let dir = Dir::new("works");
        let os = Fake::default();
        let store = WithFile::with_fallback(&os, &dir.0, true);
        store.set("vl1_a").unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some("vl1_a"));
        assert!(!dir.0.join(FILE).exists());
        store.delete().unwrap();
        assert_eq!(store.get().unwrap(), None);
    }

    #[test]
    fn game_mode_keeps_the_sign_in_in_the_file() {
        let dir = Dir::new("gamemode");
        let os = Fake::default();
        os.down(true);
        let store = WithFile::with_fallback(&os, &dir.0, true);
        store.set("vl1_game").unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some("vl1_game"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.0.join(FILE)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(!dir.0.join("device-credential.part").exists());
    }

    #[test]
    fn the_file_wins_over_an_older_keychain_entry_until_the_keychain_takes_a_new_one() {
        let dir = Dir::new("order");
        let os = Fake::default();
        let store = WithFile::with_fallback(&os, &dir.0, true);
        // signed in in Desktop Mode
        store.set("vl1_desk").unwrap();
        // signed in again in Game Mode
        os.down(true);
        store.set("vl1_game").unwrap();
        // back in Desktop Mode: the newer one, from the file
        os.down(false);
        assert_eq!(store.get().unwrap().as_deref(), Some("vl1_game"));
        // a Desktop Mode sign-in reaches the keychain and the file goes
        store.set("vl1_desk2").unwrap();
        assert!(!dir.0.join(FILE).exists());
        assert_eq!(store.get().unwrap().as_deref(), Some("vl1_desk2"));
    }

    #[test]
    fn signing_out_in_game_mode_removes_the_file() {
        let dir = Dir::new("signout");
        let os = Fake::default();
        os.down(true);
        let store = WithFile::with_fallback(&os, &dir.0, true);
        store.set("vl1_game").unwrap();
        store.delete().unwrap();
        assert!(!dir.0.join(FILE).exists());
        // with nothing in the file, the keychain's own error stands
        assert!(store.get().is_err());
        assert!(store.delete().is_err());
    }

    #[test]
    fn without_the_fallback_a_refused_keychain_is_an_error() {
        let dir = Dir::new("nofallback");
        let os = Fake::default();
        os.down(true);
        let store = WithFile::with_fallback(&os, &dir.0, false);
        assert!(store.set("vl1_x").is_err());
        assert!(!dir.0.join(FILE).exists());
    }

    #[test]
    fn a_damaged_file_reads_as_no_credential() {
        let dir = Dir::new("damaged");
        let os = Fake::default();
        let store = WithFile::with_fallback(&os, &dir.0, true);
        fs::write(dir.0.join(FILE), "vl1_\u{7}bad").unwrap();
        assert_eq!(store.get().unwrap(), None);
        fs::write(dir.0.join(FILE), "   ").unwrap();
        assert_eq!(store.get().unwrap(), None);
        fs::write(dir.0.join(FILE), "x".repeat(CREDENTIAL_MAX + 1)).unwrap();
        assert_eq!(store.get().unwrap(), None);
    }
}
