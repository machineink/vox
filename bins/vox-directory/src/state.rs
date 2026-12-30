//! The directory itself: opening the database (the schema), the router, sessions, sign-in limits.

#[allow(unused_imports)]
use super::*;

/// How often a name may change in full.
pub(super) const NAME_HOLD: u64 = 30 * 24 * 3600;
/// How much longer than `NAME_HOLD` an old name stays held: the owner may change again after
/// `NAME_HOLD`, and this week is theirs to take the old name back before anyone else can.
pub(super) const NAME_GRACE: u64 = 7 * 24 * 3600;

/// Is `name` held for an account other than `account` (any account when `None`)? Held names are
/// old names given up within `NAME_HOLD` plus `NAME_GRACE`. A SQL error counts as held: refusing is the safe side.
pub(super) fn held_by_other(db: &Connection, name: &str, account: Option<u64>) -> bool {
    db.query_row(
        "SELECT COUNT(*) FROM held_names WHERE name = ?1 AND until > ?2 AND (?3 IS NULL OR account != ?3)",
        params![name, now() as i64, account.map(|a| a as i64)],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(true)
}

impl Directory {
    pub fn open(cfg: Config) -> Result<Directory, String> {
        let db = Connection::open(&cfg.db).map_err(|e| e.to_string())?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;
             CREATE TABLE IF NOT EXISTS accounts (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 pass TEXT NOT NULL, created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS sessions (
                 hash TEXT PRIMARY KEY, account INTEGER NOT NULL, expires INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS sessions_expires ON sessions (expires);
             CREATE TABLE IF NOT EXISTS characters (
                 account INTEGER PRIMARY KEY, model TEXT NOT NULL, wear TEXT NOT NULL,
                 updated INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS identities (
                 site TEXT NOT NULL, subject TEXT NOT NULL, account INTEGER NOT NULL,
                 created INTEGER NOT NULL, PRIMARY KEY (site, subject));
             CREATE INDEX IF NOT EXISTS identities_account ON identities (account);
             CREATE TABLE IF NOT EXISTS currencies (
                 code TEXT PRIMARY KEY, name TEXT NOT NULL, world TEXT UNIQUE, issuer INTEGER,
                 supply INTEGER NOT NULL, created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS balances (
                 account INTEGER NOT NULL, currency TEXT NOT NULL, amount INTEGER NOT NULL,
                 PRIMARY KEY (account, currency));
             CREATE TABLE IF NOT EXISTS ledger (
                 id INTEGER PRIMARY KEY, at INTEGER NOT NULL, currency TEXT NOT NULL, src INTEGER,
                 dst INTEGER, amount INTEGER NOT NULL, memo TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS ledger_src ON ledger (src);
             CREATE INDEX IF NOT EXISTS ledger_dst ON ledger (dst);
             CREATE TABLE IF NOT EXISTS items (
                 id INTEGER PRIMARY KEY, account INTEGER NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL,
                 world TEXT, ref INTEGER, detail TEXT NOT NULL, acquired INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS items_account ON items (account);
             CREATE TABLE IF NOT EXISTS world_owners (world TEXT PRIMARY KEY, account INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS world_editors (world TEXT NOT NULL, account INTEGER NOT NULL, PRIMARY KEY (world, account));
             CREATE TABLE IF NOT EXISTS world_state (
                 world TEXT PRIMARY KEY, spawn TEXT NOT NULL, level TEXT NOT NULL, reported INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS whereabouts (
                 account INTEGER NOT NULL, world TEXT NOT NULL, x REAL NOT NULL, y REAL NOT NULL, z REAL NOT NULL,
                 at INTEGER NOT NULL, PRIMARY KEY (account, world));
             CREATE TABLE IF NOT EXISTS activity (
                 account INTEGER PRIMARY KEY, minutes INTEGER NOT NULL, edits INTEGER NOT NULL,
                 day INTEGER NOT NULL, earned INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS plots (
                 id INTEGER PRIMARY KEY, world TEXT NOT NULL, owner INTEGER NOT NULL, x0 INTEGER NOT NULL,
                 z0 INTEGER NOT NULL, x1 INTEGER NOT NULL, z1 INTEGER NOT NULL, grp INTEGER, created INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS plots_world ON plots (world);
             CREATE TABLE IF NOT EXISTS portals (
                 id INTEGER PRIMARY KEY, world TEXT NOT NULL, owner INTEGER NOT NULL, plot INTEGER NOT NULL,
                 x REAL NOT NULL, y REAL NOT NULL, z REAL NOT NULL, axis TEXT NOT NULL, dest TEXT NOT NULL,
                 dest_key INTEGER, created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS structures (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL, owner INTEGER NOT NULL, public TEXT,
                 version TEXT NOT NULL, derived_from INTEGER, created INTEGER NOT NULL, updated INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS structures_owner ON structures (owner);
             CREATE TABLE IF NOT EXISTS structure_versions (
                 structure INTEGER NOT NULL, version TEXT NOT NULL, author INTEGER NOT NULL, at INTEGER NOT NULL,
                 PRIMARY KEY (structure, version));
             CREATE TABLE IF NOT EXISTS structure_grants (
                 structure INTEGER NOT NULL, account INTEGER NOT NULL, right TEXT NOT NULL,
                 PRIMARY KEY (structure, account));
             CREATE INDEX IF NOT EXISTS structure_grants_account ON structure_grants (account);
             CREATE TABLE IF NOT EXISTS packs (
                 blake3 TEXT PRIMARY KEY, id TEXT NOT NULL, version TEXT NOT NULL, owner INTEGER NOT NULL,
                 state TEXT NOT NULL, size INTEGER NOT NULL, created INTEGER NOT NULL, reviewer INTEGER, reviewed INTEGER);
             CREATE INDEX IF NOT EXISTS packs_owner ON packs (owner);
             CREATE INDEX IF NOT EXISTS packs_id ON packs (id, version);
             CREATE TABLE IF NOT EXISTS pack_look (
                 blake3 TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL, slot TEXT NOT NULL,
                 label TEXT NOT NULL, PRIMARY KEY (blake3, kind, item));
             CREATE TABLE IF NOT EXISTS pack_blobs (blake3 TEXT PRIMARY KEY, zip BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS pack_moderators (account INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS witnesses (account INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS world_packs (
                 world TEXT NOT NULL, blake3 TEXT NOT NULL, PRIMARY KEY (world, blake3));
             CREATE TABLE IF NOT EXISTS friends (
                 a INTEGER NOT NULL, b INTEGER NOT NULL, since INTEGER NOT NULL, PRIMARY KEY (a, b));
             CREATE TABLE IF NOT EXISTS friend_requests (
                 src INTEGER NOT NULL, dst INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (src, dst));
             CREATE TABLE IF NOT EXISTS crews (
                 id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, leader INTEGER NOT NULL,
                 target TEXT, started INTEGER, ends INTEGER, together INTEGER NOT NULL DEFAULT 0,
                 done INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS crew_members (
                 crew INTEGER NOT NULL, account INTEGER NOT NULL, joined INTEGER NOT NULL, PRIMARY KEY (crew, account));
             CREATE TABLE IF NOT EXISTS instances (
                 id TEXT PRIMARY KEY, template TEXT NOT NULL, party INTEGER NOT NULL, created INTEGER NOT NULL,
                 ends INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS instances_party ON instances (party, template);
             CREATE TABLE IF NOT EXISTS instance_opens (party INTEGER NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS instance_opens_party ON instance_opens (party, at);
             CREATE TABLE IF NOT EXISTS crew_invites (
                 crew INTEGER NOT NULL, account INTEGER NOT NULL, by INTEGER NOT NULL, at INTEGER NOT NULL,
                 PRIMARY KEY (crew, account));
             CREATE TABLE IF NOT EXISTS portal_requests (
                 idem TEXT PRIMARY KEY, world TEXT NOT NULL, account INTEGER NOT NULL, portal INTEGER NOT NULL,
                 created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS counters (name TEXT PRIMARY KEY, value INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS held_names (
                 name TEXT PRIMARY KEY COLLATE NOCASE, account INTEGER NOT NULL, until INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS steam_tickets (hash TEXT PRIMARY KEY, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS steam_tickets_at ON steam_tickets (at);
             CREATE TABLE IF NOT EXISTS launcher_codes (
                 hash TEXT PRIMARY KEY, account INTEGER NOT NULL, challenge TEXT NOT NULL, device TEXT NOT NULL,
                 expires INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS launcher_pairings (
                 hash TEXT PRIMARY KEY, user_code TEXT NOT NULL UNIQUE, challenge TEXT NOT NULL, device TEXT NOT NULL,
                 expires INTEGER NOT NULL, account INTEGER);
             CREATE TABLE IF NOT EXISTS launcher_devices (
                 id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE, account INTEGER NOT NULL, name TEXT NOT NULL,
                 created INTEGER NOT NULL, used INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS support_bundles (
                 id TEXT PRIMARY KEY, account INTEGER NOT NULL, created INTEGER NOT NULL, size INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS support_bundles_account ON support_bundles (account, created);",
        )
        .map_err(|e| e.to_string())?;
        // databases made before pairing lack `dest_key`: add it once
        let has_key: i64 = db
            .query_row("SELECT COUNT(*) FROM pragma_table_info('portals') WHERE name = 'dest_key'", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if has_key == 0 {
            db.execute_batch("ALTER TABLE portals ADD COLUMN dest_key INTEGER").map_err(|e| e.to_string())?;
        }
        // and databases made before the doorway's size and turn lack those: old rows keep NULL, which
        // the rules show as the defaults (4 by 6, facing 0)
        for (column, kind) in [("size_w", "REAL"), ("size_h", "REAL"), ("yaw", "REAL")] {
            let has: i64 = db
                .query_row("SELECT COUNT(*) FROM pragma_table_info('portals') WHERE name = ?1", params![column], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if has == 0 {
                db.execute_batch(&format!("ALTER TABLE portals ADD COLUMN {column} {kind}")).map_err(|e| e.to_string())?;
            }
        }
        // databases made before name changes lack `renamed` (when the name last changed): add it once
        let has_renamed: i64 = db
            .query_row("SELECT COUNT(*) FROM pragma_table_info('accounts') WHERE name = 'renamed'", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if has_renamed == 0 {
            db.execute_batch("ALTER TABLE accounts ADD COLUMN renamed INTEGER").map_err(|e| e.to_string())?;
        }
        // URNs for accounts (ADR 0010) and the OAuth server's codes and refresh tokens (ADR 0015)
        // every account's tag (ADR 0011, B4)
        crate::names::migrate(&db)?;
        crate::email::migrate(&db)?;
        crate::urn::migrate(&db)?;
        // and for the worlds this directory lists (ADR 0010)
        for w in &cfg.worlds {
            crate::urn::of(&db, "world", &w.id).ok_or("couldn't give a world its URN")?;
        }
        // workspaces (ADR 0012) and every account's personal one
        crate::workspaces::migrate(&db)?;
        crate::oauth::migrate(&db)?;
        // site roles, settings and the audit log (B8)
        crate::site::migrate(&db)?;
        crate::entitlements::migrate(&db)?;
        crate::listings::migrate(&db)?;
        crate::releases::migrate(&db)?;
        crate::sessions::migrate(&db)?;
        crate::invites::migrate(&db)?;
        crate::reviews::migrate(&db)?;
        crate::quests::migrate(&db)?;
        crate::alpha::migrate(&db)?;
        crate::passkeys::migrate(&db)?;
        // accounts' presence switch (off for every account that exists now)
        crate::presence::migrate(&db)?;
        // the birth month an account gave at sign-up, when the age gate was on (B6)
        let has_birth: i64 = db
            .query_row("SELECT COUNT(*) FROM pragma_table_info('accounts') WHERE name = 'birth_month'", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if has_birth == 0 {
            db.execute_batch("ALTER TABLE accounts ADD COLUMN birth_month TEXT").map_err(|e| e.to_string())?;
        }
        // places saved at half-metre blocks are doubled once (docs/design/block-scale.md)
        if crate::rescale::migrate(&db)? {
            tracing::info!("vox-directory: places converted to {} m blocks", vox_core::BLOCK_M);
        }
        // the Void became Limbo (ADR 0008, decision 13): its stored world ids follow it once
        if crate::rename::void_to_limbo(&db)? {
            tracing::info!("vox-directory: world ids renamed from void to limbo");
        }
        // worlds belong to workspaces (ADR 0012, B9.3): the old owners and editors folded in once
        crate::editors::migrate(&db)?;
        if crate::editors::fold(&db)? {
            tracing::info!("vox-directory: world owners and editors folded into workspaces");
        }
        // and so do structures (B9.3b): each to its owner's personal workspace, once
        crate::structures::migrate(&db)?;
        if crate::structures::fold(&db)? {
            tracing::info!("vox-directory: structures folded into workspaces");
        }
        let cfg_data = cfg.data.clone();
        let catalogue = Catalogue::load(&cfg.data);
        if catalogue.characters.is_empty() {
            return Err(format!("no characters in {}/characters.json (tools/assets/build_catalogue.py makes it)", cfg.data.display()));
        }
        let replaced = crate::retired::replace(&db)?;
        if replaced > 0 {
            tracing::info!("vox-directory: {replaced} characters the game no longer has became Blue");
        }
        // the cats in outfits put their outfit on once, now the wardrobe is known (docs/design/wearable-outfits.md 4.4)
        let outfitted = crate::outfits::migrate(&db, &catalogue.wardrobe)?;
        if outfitted > 0 {
            tracing::info!("vox-directory: {outfitted} characters given their cat's outfit");
        }
        Ok(Directory(
            Arc::new(Inner {
                db: Mutex::new(db),
                key: cfg.key,
                catalogue,
                worlds: cfg.worlds,
                secure: cfg.secure_cookies,
                downloads: cfg.downloads,
                behind_proxy: cfg.behind_proxy,
                social: cfg.social,
                http: social::http(),
                world_secret: cfg.world_secret.filter(|s| !s.trim().is_empty()),
                report_every: cfg.report_every,
                instance_host: cfg.instance_host.map(|h| h.trim_end_matches('/').to_string()),
                atlases: cfg.atlases,
                reports: cfg.reports.filter(|r| !r.token.trim().is_empty()),
                publishers: std::sync::OnceLock::new(),
                release: cfg.release,
                ages: crate::gate::Ages::load(&cfg_data),
                mailer: std::sync::OnceLock::new(),
                oauth: std::sync::OnceLock::new(),
                passkeys: std::sync::OnceLock::new(),
                instances_per_hour: std::sync::atomic::AtomicI64::new(crate::game::INSTANCES_PER_HOUR),
                solo_dungeons: std::sync::atomic::AtomicBool::new(false),
                witness_tiles: Mutex::new(Vec::new()),
                presence: Mutex::new(HashMap::new()),
                packs_dir: std::sync::OnceLock::new(),
                packs_busy: tokio::sync::Mutex::new(()),
                sent: Mutex::new(reports::Limiter::default()),
                support_sent: Mutex::new(reports::Limiter::default()),
                support_grants: Mutex::new(Default::default()),
                tries: Mutex::new(HashMap::new()),
                hashing: tokio::sync::Semaphore::new(HASHING_AT_ONCE),
                dummy: Argon2::default()
                    .hash_password(random_hex(16).as_bytes(), &salt())
                    .map(|h| h.to_string())
                    .map_err(|e| e.to_string())?,
            }),
            Arc::new((cfg.web, cfg.assets, cfg.data)),
        ))
    }

    /// Put world `world` in `name`'s personal workspace, so they own it (they can then issue its
    /// currency, share it, and move it to a team's workspace). Only listed
    /// worlds, so a world that is unlisted and owned (where the pack gate lets its owner require
    /// their own pending pack, `packs::gate`) can't be made here yet: that waits for unlisted
    /// owned worlds to exist.
    pub fn own_world(&self, world: &str, name: &str) -> Result<String, String> {
        let w = self.0.worlds.iter().find(|w| w.id == world).ok_or_else(|| format!("there's no world {world} (worlds: {})", self.world_ids()))?;
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (id, name) = people::named(&db, name).map_err(|e| e.1)?;
        // into their personal workspace (ADR 0012)
        let personal: i64 = db
            .query_row(
                "SELECT w.id FROM workspaces w JOIN workspace_members m ON m.workspace = w.id WHERE w.personal = 1 AND m.account = ?1",
                params![id as i64],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        crate::site::atomically(&db, || {
            crate::editors::put_in(&db, world, personal)?;
            let urn = crate::urn::of(&db, "world", world).unwrap_or_default();
            crate::site::audit(&db, None, "world.own", &urn, &crate::urn::user(&db, id).unwrap_or_default())
        })
        .map_err(|e| e.1)?;
        Ok(format!("{name} owns {}", w.name))
    }

    /// Give `name` some authority (from the operators).
    pub fn grant(&self, name: &str, amount: i64, memo: &str) -> Result<String, String> {
        if amount <= 0 {
            return Err("grant at least 1".into());
        }
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (id, name) = people::named(&db, name).map_err(|e| e.1)?;
        game::mint(&db, id, game::AUTH, amount, memo).map_err(|e| e.to_string())?;
        Ok(format!("{name} has {} authority", game::balance(&db, id, game::AUTH)))
    }

    /// Moves a portal's creation back by `secs`, so a test can see the refund window close.
    pub fn backdate_portal(&self, key: i64, secs: u64) -> Result<(), String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.execute("UPDATE portals SET created = created - ?1 WHERE id = ?2", params![secs as i64, key]).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Moves an account's last name change back by `secs`, and the holds on its old names with
    /// it, so a test can see both the 30 days for a change and the hold on the old name end.
    pub fn backdate_rename(&self, name: &str, secs: u64) -> Result<(), String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let id: i64 = db.query_row("SELECT id FROM accounts WHERE name = ?1", params![name], |r| r.get(0)).map_err(|e| e.to_string())?;
        db.execute("UPDATE accounts SET renamed = renamed - ?1 WHERE id = ?2", params![secs as i64, id]).map_err(|e| e.to_string())?;
        db.execute("UPDATE held_names SET until = until - ?1 WHERE account = ?2", params![secs as i64, id]).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// When the account may next change its name in full: `renamed` plus `NAME_HOLD`, if that is
    /// still in the future. `None` when it may change now.
    pub(super) fn rename_after(&self, account: u64) -> Option<u64> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let renamed: Option<i64> = db.query_row("SELECT renamed FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).unwrap_or(None);
        renamed.map(|t| t as u64 + NAME_HOLD).filter(|&at| at > now())
    }

    pub(super) fn world_ids(&self) -> String {
        self.0.worlds.iter().map(|w| w.id.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// Serve the signed publisher list `bytes` (the file as written) at `GET /api/signed-packs/publishers`.
    /// It is checked here with the official key, so a bad file stops the directory starting rather
    /// than being served. Without an official key there is nothing to check it with: refuse.
    pub fn load_publishers(&self, bytes: Vec<u8>, official: Option<[u8; 32]>) -> Result<(), String> {
        let official = official.ok_or("--publishers needs the official key (the list is signed by it)")?;
        vox_core::signed_pack::verify_list(&bytes, &official).map_err(|e| format!("--publishers: {e}"))?;
        self.0.publishers.set(bytes).map_err(|_| "the publisher list is already loaded".to_string())
    }

    /// The public half of the signing key, as hex: give it to world servers.
    pub fn public_key(&self) -> String {
        auth::public_hex(&self.0.key.verifying_key())
    }

    pub fn router(&self) -> Router {
        let (web, assets, data) = &*self.1;
        Router::new()
            // liveness only: a check that the process answers, with no session and no data
            .route("/healthz", get(healthz))
            .route("/api/me", get(me))
            .route("/api/name", post(rename))
            .route("/api/password", post(set_password))
            .route("/api/signup", post(signup))
            .route("/api/signin", post(signin))
            .route("/api/signout", post(signout))
            .route("/api/catalogue", get(catalogue))
            .route("/api/character", put(set_character))
            .route("/api/token", post(token))
            .route("/api/witness/token", post(witness::witness_token))
            .route("/api/launcher/code", post(launcher::issue_code))
            .route("/api/launcher/session", post(launcher::exchange))
            .route("/api/launcher/token", post(launcher::credential_token))
            .route("/api/launcher/devices", get(launcher::devices))
            .route("/api/launcher/revoke", post(launcher::revoke))
            .route("/api/launcher/signout", post(launcher::sign_out))
            .route("/api/launcher/pair", post(pairing::start))
            .route("/api/launcher/pair/look", post(pairing::look))
            .route("/api/launcher/pair/approve", post(pairing::approve))
            .route("/api/launcher/pair/poll", post(pairing::poll))
            .route("/api/launcher/steam", post(launcher::steam_sign_in))
            .route("/api/steam/ticket", post(tickets::steam_ticket))
            .route("/api/worlds", get(worlds))
            .route("/api/version", get(version))
            .route("/api/key", get(key))
            .route("/api/signed-packs/publishers", get(publishers))
            .route("/api/report", post(reports::report))
            .route("/api/support/admit", post(support::admit))
            .route("/api/support/may-read", post(support::may_read))
            .route("/api/support/grant", post(support::use_grant))
            .route("/api/wallet", get(game::wallet))
            .route("/api/send", post(game::send))
            .route("/api/inventory", get(game::inventory))
            .route("/api/inventory/bag", put(crate::bag::set_bag))
            .route("/api/feats", get(game::feats))
            .route("/api/feats/plot", post(game::claim_plot))
            .route("/api/feats/portal", post(game::open_portal))
            .route("/api/feats/currency", post(game::issue_currency))
            .route("/api/feats/raid", post(game::start_raid))
            .route("/api/plots/share", post(game::share_plot))
            .route("/api/plots/release", post(game::release_plot))
            .route("/api/structures", post(structures::make).get(structures::mine))
            .route("/api/structures/{id}", get(structures::show))
            .route("/api/structures/version", post(structures::version))
            .route("/api/structures/grant", post(structures::grant))
            .route("/api/structures/public", post(structures::public))
            .route("/api/structures/copy", post(structures::copy))
            .route("/api/structures/delete", post(structures::delete))
            .route("/api/structures/workspace", post(structures::move_to))
            .route("/api/world/structures/{id}", get(structures::check))
            // a pack is a zip of up to the pack rules' limit: the body limit is that, not the default
            .route("/api/packs", post(packs::upload).get(packs::mine).layer(DefaultBodyLimit::max(vox_format::pack::ZIP_MAX)))
            .route("/api/packs/review", post(packs::review))
            .route("/api/collections", get(packs::collections))
            .route("/api/packs/{blake3}", get(packs::show))
            .route("/api/packs/{blake3}/files/{*path}", get(packs::public_file))
            .route("/api/world/pack/{blake3}", get(packs::world_zip))
            .route("/api/world/pack/{blake3}/{*path}", get(packs::world_file))
            .route("/api/people", get(people::people))
            .route("/api/privacy", post(crate::presence::set_privacy))
            .route("/api/friends", post(people::befriend))
            .route("/api/friends/answer", post(people::answer_friend))
            .route("/api/friends/remove", post(people::unfriend))
            .route("/api/crews", post(people::new_crew))
            .route("/api/crews/invite", post(people::invite))
            .route("/api/crews/answer", post(people::answer_invite))
            .route("/api/crews/leave", post(people::leave))
            .route("/api/world/report", post(game::report))
            .route("/api/world/travel", post(game::travel))
            .route("/api/world/objective", post(game::objective))
            .route("/api/world/portal", post(game::world_portal))
            .route("/api/world/portal/refund", post(game::refund_portal))
            .route("/api/world/portal/link", post(game::link_portal))
            .route("/api/world/portal/update", post(game::update_portal))
            .route("/api/world/portal/remove", post(game::remove_portal))
            .route("/api/worlds/editors", post(editors::change).get(editors::list))
            .route("/api/worlds/workspace", post(editors::move_to))
            .route("/api/world/{id}/editor", get(editors::check))
            .route("/api/world/quests", get(quests::list).put(quests::put))
            .route("/api/world/{id}/rules", get(game::rules))
            .route("/.well-known/oauth-authorization-server", get(oauth::metadata))
            .route("/auth/oauth/authorize", get(oauth::authorize))
            .route("/api/oauth/token", post(oauth::token).options(oauth::preflight))
            .route("/api/oauth/revoke", post(oauth::revoke).options(oauth::preflight))
            .route("/api/oauth/jwks", get(oauth::jwks))
            .route("/api/oauth/session", post(oauth::session))
            .route("/api/oauth/introspect", post(oauth::introspect))
            .route("/api/oauth/reads/{read}", post(oauth::read))
            .route("/api/admin/settings", get(site::settings).put(site::set_setting))
            .route("/api/admin/audit", get(site::audit_log))
            .route("/api/admin/roles", get(site::list_roles).post(site::set_role))
            .route("/api/admin/entitlements", get(entitlements::list).post(entitlements::give))
            .route("/api/admin/entitlements/revoke", post(entitlements::revoke))
            .route("/api/me/entitlements", get(entitlements::mine))
            .route("/api/alpha/codes", get(alpha::mine).post(alpha::issue))
            .route("/api/alpha/revoke", post(alpha::revoke))
            .route("/api/alpha/hold", post(alpha::hold))
            .route("/api/age/hold", post(gate::hold))
            .route("/api/identities", get(identities::list))
            .route("/api/identities/unlink", post(identities::unlink))
            // a WebAuthn answer is a few kilobytes: the limit is well under the default
            .route("/api/passkeys", get(passkeys::list))
            .route("/api/passkeys/remove", post(passkeys::remove))
            .route("/api/passkeys/register/start", post(passkeys::register_start))
            .route("/api/passkeys/register/finish", post(passkeys::register_finish).layer(DefaultBodyLimit::max(64 * 1024)))
            .route("/api/passkeys/signin/start", post(passkeys::signin_start))
            .route("/api/passkeys/signin/finish", post(passkeys::signin_finish).layer(DefaultBodyLimit::max(64 * 1024)))
            .route("/api/email", get(email::show).post(email::ask))
            .route("/api/email/verify", post(email::verify))
            .route("/urn/{urn}", get(urn::resolve))
            .route("/api/workspaces", get(workspaces::mine).post(workspaces::create))
            .route("/api/workspaces/{urn}", get(workspaces::show))
            .route("/api/workspaces/{urn}/members", post(workspaces::set_member))
            .route("/api/workspaces/{urn}/members/remove", post(workspaces::remove_member))
            .route("/api/workspaces/{urn}/listings", get(listings::of_workspace).post(listings::create))
            .route("/api/listings", get(listings::browse))
            .route("/api/listings/{urn}", get(listings::show).post(listings::change))
            .route("/api/listings/{urn}/shares", post(listings::share))
            .route("/api/admin/listings/feature", post(listings::feature))
            .route("/api/listings/{urn}/releases", get(releases::of_listing).post(releases::create))
            .route("/api/releases/{urn}", get(releases::show).post(releases::change))
            .route("/api/releases/{urn}/submit", post(releases::submit))
            .route("/api/releases/{urn}/withdraw", post(releases::withdraw))
            .route("/api/releases/{urn}/pin", post(sessions::pin))
            .route("/api/sessions", get(sessions::list).post(sessions::launch))
            .route("/api/sessions/{urn}/join", post(sessions::join))
            .route("/api/invites", get(invites::mine).post(invites::make))
            .route("/api/invites/revoke", post(invites::revoke))
            .route("/api/invites/{token}", get(invites::look))
            .route("/api/invites/{token}/accept", post(invites::accept))
            // an invite link (C5): the page reads the token from its path
            .route_service("/i/{token}", ServeFile::new(web.join("invite.html")))
            .route("/api/admin/releases", get(releases::queue))
            .route("/api/admin/releases/review", post(releases::review))
            .route("/api/reviews/queue", get(reviews::queue))
            .route("/api/reviews", post(reviews::file))
            .route("/api/admin/review-cases", get(reviews::cases))
            .route_service("/review", ServeFile::new(web.join("review.html")))
            .route("/api/oauth/consent", get(oauth::consent_info).post(oauth::consent_answer))
            .route("/api/me/apps", get(oauth::my_apps))
            .route("/api/me/apps/sign-out", post(oauth::sign_out_app))
            .route_service("/oauth", ServeFile::new(web.join("oauth.html")))
            .route_service("/signed-in", ServeFile::new(web.join("signed-in.html")))
            .route_service("/apps", ServeFile::new(web.join("apps.html")))
            .route_service("/admin", ServeFile::new(web.join("admin.html")))
            .route_service("/workspaces", ServeFile::new(web.join("workspaces.html")))
            .route_service("/sessions", ServeFile::new(web.join("sessions.html")))
            .route_service("/consent", ServeFile::new(web.join("consent.html")))
            .route("/auth/steam", get(social::steam_start))
            .route("/auth/steam/return", get(social::steam_return))
            .route("/auth/discord", get(social::discord_start))
            .route("/auth/discord/return", get(social::discord_return))
            .route_service("/", ServeFile::new(web.join("index.html")))
            .route_service("/create", ServeFile::new(web.join("create.html")))
            .route_service("/play", ServeFile::new(web.join("play.html")))
            .route_service("/edit", ServeFile::new(web.join("edit.html")))
            .route_service("/inventory", ServeFile::new(web.join("inventory.html")))
            .route_service("/friends", ServeFile::new(web.join("friends.html")))
            .route_service("/help", ServeFile::new(web.join("help.html")))
            .route_service("/launcher", ServeFile::new(web.join("launcher.html")))
            .route_service("/pair", ServeFile::new(web.join("pair.html")))
            .nest_service("/assets", ServeDir::new(assets))
            .nest_service("/data", ServeDir::new(data))
            // the browser client is big: served pre-compressed when tools/dev/build_web.sh made the
            // .br / .gz files
            .fallback_service(ServeDir::new(web).precompressed_br().precompressed_gzip())
            .layer(axum::middleware::from_fn(headers))
            .with_state(self.clone())
    }

    /// Where a request came from (for counting sign-in tries).
    pub(super) fn visitor(&self, addr: SocketAddr, h: &HeaderMap) -> String {
        if self.0.behind_proxy {
            if let Some(ip) = h.get("cf-connecting-ip").and_then(|v| v.to_str().ok()) {
                return ip.trim().to_string();
            }
            if let Some(ip) = h.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()) {
                return ip.trim().to_string();
            }
        }
        addr.ip().to_string()
    }

    /// Work out a password hash (or check one) with at most a few at a time; `None` when it's
    /// been too busy for a few seconds.
    pub(super) async fn hash_work<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let permit = tokio::time::timeout(Duration::from_secs(5), self.0.hashing.acquire()).await.ok()?.ok()?;
        let out = tokio::task::spawn_blocking(f).await.ok();
        drop(permit);
        out
    }

    /// Too many sign-in tries from `who` lately?
    pub(super) fn tried(&self, who: &str) -> bool {
        self.tried_up_to(who, ATTEMPTS)
    }

    /// Is `who` over its tries in the window already? Counts nothing: for a limit that counts
    /// only failures (`tried` on each failure), checked before the attempt.
    pub(super) fn over_tries(&self, who: &str) -> bool {
        let t = self.0.tries.lock().unwrap_or_else(|e| e.into_inner());
        let who: String = who.chars().take(80).collect();
        t.get(&who).is_some_and(|(n, at)| *n > ATTEMPTS && at.elapsed() < WINDOW)
    }

    pub(super) fn tried_up_to(&self, who: &str, most: u32) -> bool {
        let mut t = self.0.tries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        t.retain(|_, (_, at)| now.duration_since(*at) < WINDOW);
        // keys are bounded (names are cut short), and so is the table: when it's full, anyone
        // not already in it waits (under attack, refusing beats running out of memory)
        let who: String = who.chars().take(80).collect();
        if t.len() >= MAX_TRACKED && !t.contains_key(&who) {
            return true;
        }
        let e = t.entry(who).or_insert((0, now));
        e.0 += 1;
        e.0 > most
    }

    /// The account a request's session cookie belongs to.
    pub(super) fn account(&self, h: &HeaderMap) -> Option<(u64, String)> {
        let cookie = cookie(h, COOKIE)?;
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row(
            "SELECT a.id, a.name FROM sessions s JOIN accounts a ON a.id = s.account WHERE s.hash = ?1 AND s.expires > ?2",
            params![sha(&cookie), now() as i64],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    }

    pub(super) fn character(&self, account: u64) -> Option<Character> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT model, wear FROM characters WHERE account = ?1", params![account as i64], |r| {
            Ok(Character {
                model: r.get(0)?,
                wear: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(),
            })
        })
        .optional()
        .ok()
        .flatten()
    }

    /// A new session for `account`: its cookie.
    pub(super) fn session(&self, account: u64) -> HeaderValue {
        let token = random_hex(32);
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = db.execute("DELETE FROM sessions WHERE expires < ?1", params![now() as i64]);
        let _ = db.execute(
            "INSERT INTO sessions (hash, account, expires) VALUES (?1, ?2, ?3)",
            params![sha(&token), account as i64, (now() + SESSION) as i64],
        );
        let secure = if self.0.secure { "; Secure" } else { "" };
        HeaderValue::from_str(&format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION}{secure}")).expect("cookie")
    }
}

/// GET /healthz: `200 ok` while the process answers. It reads no state, so a database that is busy
/// or locked does not make the process look down.
pub(super) async fn healthz() -> &'static str {
    "ok"
}

/// GET /api/signed-packs/publishers: the signed list as it was loaded. A short cache, so a changed list
/// is picked up within minutes; no list loaded is a 404.
pub(super) async fn publishers(State(d): State<Directory>) -> Response {
    match d.0.publishers.get() {
        Some(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "public, max-age=300")],
            bytes.clone(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
