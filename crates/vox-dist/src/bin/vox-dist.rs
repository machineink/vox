//! vox-dist: the command CI runs to make the launcher's release key, sign files, and build and
//! check the signed download index (`index.json`, `index.json.sig`).
//!
//! `keygen` prints a new seed once, for the `VOX_RELEASE_KEY` CI secret. Every other command
//! reads the seed from that environment variable and never prints it. The rules for the
//! documents are in the library (`vox_dist`); this file only reads and writes files.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::time::{SystemTime, UNIX_EPOCH};

use ed25519_dalek::Signer;
use vox_dist::{
    Index, Manifest, Platform, PlatformRef, Product, SigningKey, VERSIONS_MAX, Version, sha256_hex,
    valid_version_id, verifying_key_from_hex,
};

const USAGE: &str = "usage:
  vox-dist keygen                         new seed and public key (run on Linux or macOS)
  vox-dist public                         public key of VOX_RELEASE_KEY
  vox-dist sign <file> [--out <path>]     sign a file's bytes with VOX_RELEASE_KEY
  vox-dist verify <index.json> <index.json.sig> --key <public hex> [--product game|avatar]
  vox-dist index --out <path> [--old <index.json>] --add <id> --protocol <n>
                 --platform <p>=<manifest.json>... [--channel <name>]...
                 [--released <unix>] [--generated <unix>] [--product game|avatar]
  (--product: which product's index; game when the flag is left out)";

/// Exit 2 for a bad command line, exit 1 for a failure.
enum CliError {
    Usage(String),
    Failed(String),
}

fn usage<T>(message: impl Into<String>) -> Result<T, CliError> {
    Err(CliError::Usage(message.into()))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => print!("{out}"),
        Err(CliError::Usage(m)) => {
            eprintln!("vox-dist: {m}\n{USAGE}");
            exit(2);
        }
        Err(CliError::Failed(m)) => {
            eprintln!("vox-dist: {m}");
            exit(1);
        }
    }
}

/// Run one command. Returns what goes to stdout.
fn run(args: &[String]) -> Result<String, CliError> {
    let Some((cmd, rest)) = args.split_first() else {
        return usage("no command given");
    };
    match cmd.as_str() {
        "keygen" => {
            parse_args(rest, &[], 0)?;
            let seed = random_seed().map_err(CliError::Failed)?;
            Ok(keygen_text(&seed))
        }
        "public" => {
            parse_args(rest, &[], 0)?;
            let seed = release_seed()?;
            Ok(format!("public {}\n", public_hex(&seed)))
        }
        "sign" => {
            let a = parse_args(rest, &["out"], 1)?;
            let file = PathBuf::from(&a.positional[0]);
            let out = match a.single("out")? {
                Some(path) => PathBuf::from(path),
                None => sig_path(&file),
            };
            let seed = release_seed()?;
            let bytes = read_file(&file.to_string_lossy())?;
            write_file(&out.to_string_lossy(), sign_text(&seed, &bytes).as_bytes())?;
            Ok(String::new())
        }
        "verify" => {
            let a = parse_args(rest, &["key", "product"], 2)?;
            let key = need(a.single("key")?, "--key <public hex>")?;
            let product = product_of(&a)?;
            let index_path = &a.positional[0];
            let sig_file = &a.positional[1];
            let bytes = read_file(index_path)?;
            let sig = fs::read_to_string(sig_file)
                .map_err(|e| CliError::Failed(format!("cannot read {sig_file}: {e}")))?;
            let index = verify_index(product, &bytes, &sig, key).map_err(CliError::Failed)?;
            Ok(summary(&index))
        }
        "index" => {
            let a = parse_args(
                rest,
                &[
                    "out",
                    "old",
                    "add",
                    "protocol",
                    "platform",
                    "channel",
                    "released",
                    "generated",
                    "product",
                ],
                0,
            )?;
            let product = product_of(&a)?;
            let out = need(a.single("out")?, "--out <path>")?;
            let id = need(a.single("add")?, "--add <id>")?;
            let protocol: u32 =
                number(need(a.single("protocol")?, "--protocol <n>")?, "--protocol")?;
            let mut manifests = Vec::new();
            for spec in a.all("platform") {
                let Some((name, path)) = spec.split_once('=') else {
                    return usage("--platform takes <platform>=<manifest.json>");
                };
                let Some(platform) = Platform::parse(name) else {
                    return usage(format!("unknown platform {name:?}"));
                };
                manifests.push((platform, read_file(path)?));
            }
            let old = match a.single("old")? {
                Some(path) => Some(read_file(path)?),
                None => None,
            };
            let released = match a.single("released")? {
                Some(s) => number(s, "--released")?,
                None => now()?,
            };
            let generated = match a.single("generated")? {
                Some(s) => number(s, "--generated")?,
                None => now()?,
            };
            let channels: Vec<String> = a.all("channel").into_iter().map(String::from).collect();
            let new = NewVersion {
                id: id.to_string(),
                protocol,
                released,
                manifests,
            };
            let (bytes, warnings) =
                build_index(product, old.as_deref(), &new, &channels, generated)
                    .map_err(CliError::Failed)?;
            for w in warnings {
                eprintln!("vox-dist: {w}");
            }
            write_file(out, &bytes)?;
            Ok(String::new())
        }
        "help" | "-h" | "--help" => Ok(format!("{USAGE}\n")),
        other => usage(format!("unknown command {other:?}")),
    }
}

/// `--product game|avatar`: the product whose index a command reads or writes. The game is the
/// default, so a command without the flag handles the launcher's own index.
fn product_of(a: &Args) -> Result<Product, CliError> {
    match a.single("product")? {
        None | Some("game") => Ok(Product::Game),
        Some("avatar") => Ok(Product::Avatar),
        Some(other) => usage(format!("--product takes game or avatar, not {other:?}")),
    }
}

/// The flags and positional arguments of one command.
struct Args {
    positional: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Args {
    /// The value of a flag that may be given once.
    fn single(&self, name: &str) -> Result<Option<&str>, CliError> {
        let mut values = self.all(name).into_iter();
        let first = values.next();
        if values.next().is_some() {
            return usage(format!("--{name} is given more than once"));
        }
        Ok(first)
    }

    /// Every value of a flag that may repeat, in the order given.
    fn all(&self, name: &str) -> Vec<&str> {
        self.flags
            .iter()
            .filter(|(n, _)| n.as_str() == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Split `rest` into flags (only the names in `known`, each with a value) and positional
/// arguments. The count of positional arguments must be `positional`.
fn parse_args(rest: &[String], known: &[&str], positional: usize) -> Result<Args, CliError> {
    let mut a = Args {
        positional: Vec::new(),
        flags: Vec::new(),
    };
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.strip_prefix("--") {
            Some(name) => {
                if !known.contains(&name) {
                    return usage(format!("unknown option --{name}"));
                }
                let Some(value) = it.next() else {
                    return usage(format!("--{name} needs a value"));
                };
                a.flags.push((name.to_string(), value.clone()));
            }
            None => a.positional.push(arg.clone()),
        }
    }
    if a.positional.len() != positional {
        return usage(format!(
            "expected {positional} file argument(s), got {}",
            a.positional.len()
        ));
    }
    Ok(a)
}

fn need<'a>(value: Option<&'a str>, what: &str) -> Result<&'a str, CliError> {
    value.ok_or_else(|| CliError::Usage(format!("missing {what}")))
}

fn number<T: std::str::FromStr>(text: &str, what: &str) -> Result<T, CliError> {
    text.parse()
        .map_err(|_| CliError::Usage(format!("{what} must be a whole number")))
}

fn now() -> Result<u64, CliError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| CliError::Failed("the system clock is before 1970".into()))
}

fn read_file(path: &str) -> Result<Vec<u8>, CliError> {
    fs::read(path).map_err(|e| CliError::Failed(format!("cannot read {path}: {e}")))
}

fn write_file(path: &str, bytes: &[u8]) -> Result<(), CliError> {
    fs::write(path, bytes).map_err(|e| CliError::Failed(format!("cannot write {path}: {e}")))
}

/// `<file>.sig`, the default place for a signature.
fn sig_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".sig");
    PathBuf::from(s)
}

/// The release seed, from `VOX_RELEASE_KEY`. Errors never repeat its value.
fn release_seed() -> Result<[u8; 32], CliError> {
    let text = env::var("VOX_RELEASE_KEY")
        .map_err(|_| CliError::Failed("VOX_RELEASE_KEY is not set or is not text".into()))?;
    parse_seed(&text).map_err(CliError::Failed)
}

/// A seed from 64 hex digits (either case). Surrounding whitespace is ignored, since a secret
/// set from a file often ends in a newline. Nothing else is accepted.
fn parse_seed(text: &str) -> Result<[u8; 32], String> {
    let t = text.trim();
    let bad = || "a release seed is 64 hex digits".to_string();
    if t.len() != 64 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        // The digits were checked above, so each pair parses.
        *byte = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

/// 32 bytes from the operating system. Windows has no `/dev/urandom`, so keys are made on
/// Linux or macOS and the seed is then stored as the CI secret.
#[cfg(unix)]
fn random_seed() -> Result<[u8; 32], String> {
    use std::io::Read;
    let mut seed = [0u8; 32];
    let mut f =
        fs::File::open("/dev/urandom").map_err(|e| format!("cannot open /dev/urandom: {e}"))?;
    f.read_exact(&mut seed)
        .map_err(|e| format!("cannot read /dev/urandom: {e}"))?;
    Ok(seed)
}

#[cfg(not(unix))]
fn random_seed() -> Result<[u8; 32], String> {
    Err("keygen reads /dev/urandom: run keygen on Linux or macOS, not Windows".into())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn public_hex(seed: &[u8; 32]) -> String {
    hex(&SigningKey::from_bytes(seed).verifying_key().to_bytes())
}

fn keygen_text(seed: &[u8; 32]) -> String {
    format!("seed {}\npublic {}\n", hex(seed), public_hex(seed))
}

/// The signature file's text for `bytes`: 128 lowercase hex digits and a newline.
fn sign_text(seed: &[u8; 32], bytes: &[u8]) -> String {
    let sig = SigningKey::from_bytes(seed).sign(bytes).to_bytes();
    format!("{}\n", hex(&sig))
}

/// Check the index's bytes against its signature text and the public key, then parse them as
/// `product`'s index.
fn verify_index(
    product: Product,
    index_bytes: &[u8],
    sig_text: &str,
    key_hex: &str,
) -> Result<Index, String> {
    let key = verifying_key_from_hex(key_hex).map_err(|e| e.to_string())?;
    Index::parse_verified_for(index_bytes, sig_text, &key, product).map_err(|e| e.to_string())
}

fn summary(index: &Index) -> String {
    let channels: Vec<String> = index
        .channels
        .iter()
        .map(|(name, id)| format!("{name}={id}"))
        .collect();
    format!(
        "ok: {} versions, channels: {}\n",
        index.versions.len(),
        channels.join(" ")
    )
}

/// A version to add to the index: its id, protocol and release time, and one manifest per platform.
struct NewVersion {
    id: String,
    protocol: u32,
    released: u64,
    manifests: Vec<(Platform, Vec<u8>)>,
}

/// Add `new` to the index `old` (or to an empty index) and point `channels` at it, for `product`.
/// Returns the index's JSON (not yet signed) and the warnings to show. The result is parsed again
/// before it is returned, so an index this tool writes always passes the launcher's checks.
fn build_index(
    product: Product,
    old: Option<&[u8]>,
    new: &NewVersion,
    channels: &[String],
    generated: u64,
) -> Result<(Vec<u8>, Vec<String>), String> {
    if !valid_version_id(&new.id) {
        return Err(format!(
            "version id {:?} is not valid: v, then 1 to 63 letters, digits, . _ or -",
            new.id
        ));
    }
    if new.manifests.is_empty() {
        return Err("give at least one --platform <p>=<manifest.json>".into());
    }

    // Each manifest is checked against the version it is listed under, so a manifest for
    // another version is refused here, not after it is in the index.
    let mut platforms = BTreeMap::new();
    for (platform, bytes) in &new.manifests {
        if !product.platforms().contains(platform) {
            return Err(format!(
                "{} is not a platform {product:?} ships",
                platform.as_str()
            ));
        }
        let pin = PlatformRef {
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
        };
        Manifest::parse(bytes, &pin, &new.id, *platform)
            .map_err(|e| format!("{} manifest: {e}", platform.as_str()))?;
        if platforms
            .insert(platform.as_str().to_string(), pin)
            .is_some()
        {
            return Err(format!("--platform {} is given twice", platform.as_str()));
        }
    }

    let mut index = match old {
        Some(bytes) => {
            Index::parse_unverified_for(bytes, product).map_err(|e| format!("--old: {e}"))?
        }
        None => Index {
            schema: 1,
            generated,
            channels: BTreeMap::new(),
            versions: Vec::new(),
        },
    };
    index.generated = generated;

    let mut warnings = Vec::new();
    let version = Version {
        id: new.id.clone(),
        protocol: new.protocol,
        released: new.released,
        platforms,
    };
    // The launcher compares ids ignoring case (each version is a folder), so replace on that.
    let lower = new.id.to_ascii_lowercase();
    match index
        .versions
        .iter()
        .position(|v| v.id.to_ascii_lowercase() == lower)
    {
        Some(i) => {
            let old_id = index.versions[i].id.clone();
            warnings.push(format!("replacing {old_id} in the index"));
            // channels that named the old spelling follow the replacement
            for target in index.channels.values_mut() {
                if *target == old_id {
                    *target = version.id.clone();
                }
            }
            index.versions[i] = version;
        }
        None => index.versions.push(version),
    }
    for name in channels {
        index.channels.insert(name.clone(), new.id.clone());
    }

    // Over the limit, drop the oldest versions that no channel names.
    while index.versions.len() > VERSIONS_MAX {
        let pinned: HashSet<String> = index.channels.values().cloned().collect();
        let oldest = index
            .versions
            .iter()
            .enumerate()
            .filter(|(_, v)| !pinned.contains(&v.id))
            .min_by_key(|(_, v)| v.released)
            .map(|(i, _)| i);
        match oldest {
            Some(i) => {
                let gone = index.versions.remove(i);
                warnings.push(format!(
                    "dropping {} (the index holds at most {VERSIONS_MAX} versions)",
                    gone.id
                ));
            }
            None => {
                return Err(format!(
                    "the index is over {VERSIONS_MAX} versions and every one is named by a channel"
                ));
            }
        }
    }

    let out = index.to_json();
    Index::parse_unverified_for(&out, product)
        .map_err(|e| format!("the index written does not pass its own checks: {e}"))?;
    Ok((out, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];

    fn chans(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    /// A manifest for `version` on `platform`, with one exec file.
    fn manifest(version: &str, platform: Platform) -> Vec<u8> {
        format!(
            r#"{{ "schema": 1, "version": "{version}", "platform": "{}", "entry": "vox-client",
                 "files": [ {{ "path": "vox-client", "sha256": "{}", "size": 10, "exec": true }} ] }}"#,
            platform.as_str(),
            sha256_hex(b"object")
        )
        .into_bytes()
    }

    fn new_version(id: &str, protocol: u32, released: u64, platforms: &[Platform]) -> NewVersion {
        NewVersion {
            id: id.to_string(),
            protocol,
            released,
            manifests: platforms.iter().map(|&p| (p, manifest(id, p))).collect(),
        }
    }

    #[test]
    fn sign_then_verify_round_trip() {
        let new = new_version("v0.3.0", 14, 1_795_700_000, &[Platform::LinuxX64]);
        let (bytes, warnings) = build_index(
            Product::Game,
            None,
            &new,
            &chans(&["stable"]),
            1_795_700_000,
        )
        .unwrap();
        assert!(warnings.is_empty());

        let sig = sign_text(&SEED, &bytes);
        assert_eq!(sig.len(), 129);
        assert!(sig.ends_with('\n'));
        assert!(
            sig.trim_end()
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );

        let index = verify_index(Product::Game, &bytes, &sig, &public_hex(&SEED)).unwrap();
        assert_eq!(index.channel("stable").unwrap().id, "v0.3.0");

        // a changed byte fails the signature, and so does another key
        let text = String::from_utf8(bytes.clone()).unwrap();
        let changed = text.replacen("\"protocol\":14", "\"protocol\":15", 1);
        assert_ne!(changed, text);
        assert!(verify_index(Product::Game, changed.as_bytes(), &sig, &public_hex(&SEED)).is_err());
        assert!(verify_index(Product::Game, &bytes, &sig, &public_hex(&[8; 32])).is_err());
    }

    #[test]
    fn index_from_two_manifests_verifies_after_signing() {
        let new = new_version(
            "v0.3.0",
            14,
            100,
            &[Platform::LinuxX64, Platform::WindowsX64],
        );
        let (bytes, _) =
            build_index(Product::Game, None, &new, &chans(&["stable", "beta"]), 100).unwrap();
        let sig = sign_text(&SEED, &bytes);
        let index = verify_index(Product::Game, &bytes, &sig, &public_hex(&SEED)).unwrap();
        let v = index.version("v0.3.0").unwrap();
        assert_eq!(v.platforms.len(), 2);
        assert!(v.platform(Platform::LinuxX64).is_some());
        assert!(v.platform(Platform::WindowsX64).is_some());
        assert_eq!(index.channel("beta").unwrap().id, "v0.3.0");
    }

    #[test]
    fn old_index_keeps_its_versions() {
        let first = new_version("v0.3.0", 14, 100, &[Platform::LinuxX64]);
        let (old, _) = build_index(Product::Game, None, &first, &chans(&["stable"]), 100).unwrap();
        let second = new_version("v0.3.1", 14, 200, &[Platform::LinuxX64]);
        let (bytes, warnings) =
            build_index(Product::Game, Some(&old), &second, &chans(&["beta"]), 200).unwrap();
        assert!(warnings.is_empty());

        let index = Index::parse_unverified(&bytes).unwrap();
        assert!(index.version("v0.3.0").is_some());
        assert!(index.version("v0.3.1").is_some());
        assert_eq!(index.channel("stable").unwrap().id, "v0.3.0");
        assert_eq!(index.channel("beta").unwrap().id, "v0.3.1");
        assert_eq!(index.generated, 200);
    }

    #[test]
    fn readding_an_id_replaces_it() {
        let first = new_version("v0.3.0", 14, 100, &[Platform::LinuxX64]);
        let (old, _) = build_index(Product::Game, None, &first, &chans(&["stable"]), 100).unwrap();
        let again = new_version("v0.3.0", 15, 300, &[Platform::WindowsX64]);
        let (bytes, warnings) =
            build_index(Product::Game, Some(&old), &again, &chans(&["stable"]), 300).unwrap();
        assert_eq!(warnings.len(), 1);

        let index = Index::parse_unverified(&bytes).unwrap();
        assert_eq!(index.versions.len(), 1);
        let v = index.version("v0.3.0").unwrap();
        assert_eq!(v.protocol, 15);
        assert_eq!(v.released, 300);
        let names: Vec<&str> = v.platforms.keys().map(String::as_str).collect();
        assert_eq!(names, ["windows-x64"]);
    }

    #[test]
    fn manifest_for_another_version_is_refused() {
        let new = NewVersion {
            id: "v0.3.1".into(),
            protocol: 14,
            released: 1,
            manifests: vec![(Platform::LinuxX64, manifest("v0.3.0", Platform::LinuxX64))],
        };
        let err = build_index(Product::Game, None, &new, &[], 1).unwrap_err();
        assert!(err.contains("is for v0.3.0"), "{err}");
    }

    #[test]
    fn bad_channel_name_is_refused() {
        let new = new_version("v0.3.0", 14, 1, &[Platform::LinuxX64]);
        assert!(build_index(Product::Game, None, &new, &chans(&["Beta"]), 1).is_err());
    }

    #[test]
    fn seed_must_be_64_hex_digits() {
        let good = "07".repeat(32);
        assert_eq!(parse_seed(&good).unwrap(), SEED);
        assert_eq!(
            parse_seed(&format!("{}\n", good.to_uppercase())).unwrap(),
            SEED
        );
        let bad = vec![
            String::new(),
            "07".to_string(),
            good[1..].to_string(),
            format!("{good}0"),
            format!("+{}", &good[1..]),
            format!("zz{}", &good[2..]),
            format!("0 {}", &good[2..]),
        ];
        for text in bad {
            assert!(parse_seed(&text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn keygen_prints_seed_and_public_lines() {
        let text = keygen_text(&SEED);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], format!("seed {}", "07".repeat(32)));
        assert_eq!(lines[1], format!("public {}", public_hex(&SEED)));
    }

    #[test]
    fn oldest_unpinned_versions_are_dropped_at_the_limit() {
        let versions: Vec<Version> = (0..VERSIONS_MAX)
            .map(|i| Version {
                id: format!("v0.{i}"),
                protocol: 14,
                released: i as u64 + 1,
                platforms: BTreeMap::new(),
            })
            .collect();
        let mut channels = BTreeMap::new();
        channels.insert("stable".to_string(), format!("v0.{}", VERSIONS_MAX - 1));
        let old = Index {
            schema: 1,
            generated: 0,
            channels,
            versions,
        };
        let old_bytes = old.to_json();

        let new = new_version("v9.9.9", 14, 1_000_000, &[Platform::LinuxX64]);
        let (bytes, warnings) = build_index(Product::Game, Some(&old_bytes), &new, &[], 5).unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("v0.0"), "{warnings:?}");

        let index = Index::parse_unverified(&bytes).unwrap();
        assert_eq!(index.versions.len(), VERSIONS_MAX);
        assert!(index.version("v0.0").is_none());
        assert!(
            index.version("v0.255").is_some(),
            "the channel's version is kept"
        );
        assert!(index.version("v9.9.9").is_some());
    }

    #[test]
    fn avatar_index_takes_protocol_zero_and_its_own_platforms() {
        let new = new_version("v0.1.0", 0, 100, &[Platform::WindowsX64]);
        let (bytes, _) =
            build_index(Product::Avatar, None, &new, &chans(&["stable"]), 100).unwrap();
        let sig = sign_text(&SEED, &bytes);
        let index = verify_index(Product::Avatar, &bytes, &sig, &public_hex(&SEED)).unwrap();
        assert_eq!(index.channel("stable").unwrap().id, "v0.1.0");
        // the game's checks refuse the avatar's protocol 0
        assert!(verify_index(Product::Game, &bytes, &sig, &public_hex(&SEED)).is_err());
    }

    #[test]
    fn avatar_index_refuses_a_game_protocol_and_a_macos_build() {
        let game_protocol = new_version("v0.1.0", 14, 100, &[Platform::WindowsX64]);
        assert!(build_index(Product::Avatar, None, &game_protocol, &[], 100).is_err());
        let mac = new_version("v0.1.0", 0, 100, &[Platform::MacosUniversal]);
        let err = build_index(Product::Avatar, None, &mac, &[], 100).unwrap_err();
        assert!(err.contains("macos-universal"), "{err}");
    }

    #[test]
    fn game_index_refuses_protocol_zero() {
        let new = new_version("v0.3.0", 0, 100, &[Platform::LinuxX64]);
        assert!(build_index(Product::Game, None, &new, &[], 100).is_err());
    }

    #[test]
    fn product_flag_defaults_to_the_game_and_takes_avatar() {
        let args =
            |flags: &[&str]| -> Vec<String> { flags.iter().map(|s| s.to_string()).collect() };
        let parsed = |flags: &[&str]| -> Result<Product, ()> {
            let a = parse_args(&args(flags), &["product"], 0).map_err(|_| ())?;
            product_of(&a).map_err(|_| ())
        };
        assert_eq!(parsed(&[]), Ok(Product::Game));
        assert_eq!(parsed(&["--product", "game"]), Ok(Product::Game));
        assert_eq!(parsed(&["--product", "avatar"]), Ok(Product::Avatar));
        assert!(parsed(&["--product", "Avatar"]).is_err());
        assert!(parsed(&["--product", "avatar", "--product", "game"]).is_err());
    }
}
