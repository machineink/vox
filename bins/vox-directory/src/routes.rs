//! The account pages' API: signing up, in and out, who you are, the catalogue, your character,
//! changing your name, setting or changing your password, launch tokens, the worlds, the public key; and the headers every answer gets.

#[allow(unused_imports)]
use super::*;

/// Every response: no framing by other sites, no sniffing, and a tight content policy for
/// the pages (the browser client needs WebAssembly). And what Cloudflare (or a browser) may
/// keep: the game's files for five minutes (purge Cloudflare's cache after a release), the
/// API and sign-ins never, the pages only after checking back.
pub(super) async fn headers(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let path = req.uri().path().to_string();
    let mut r = next.run(req).await;
    let keep = if path.starts_with("/api/") || path.starts_with("/auth/") {
        "no-store"
    } else if ["/pkg/", "/assets/", "/data/"].iter().any(|p| path.starts_with(p)) && r.status().is_success() {
        "public, max-age=300"
    } else {
        "no-cache"
    };
    let h = r.headers_mut();
    if !h.contains_key(header::CACHE_CONTROL) {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
    }
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    h.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; \
             img-src 'self' data: blob:; connect-src 'self' blob: data: ws: wss: http: https:; frame-ancestors 'none'",
        ),
    );
    r
}

pub(super) fn json_only(h: &HeaderMap) -> Res<()> {
    let ok = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    if ok { Ok(()) } else { Err(ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send JSON".into())) }
}

#[derive(Deserialize)]
pub(super) struct Login {
    name: String,
    password: String,
    /// an alpha code, asked for only while the site's `alpha_gate` is on (B7)
    #[serde(default)]
    alpha: Option<String>,
    /// `YYYY-MM`, asked for only while the site's `age_gate` is on (B6)
    #[serde(default)]
    birth_month: Option<String>,
}

pub(super) async fn signup(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(l): Json<Login>,
) -> Res<Response> {
    json_only(&h)?;
    if d.tried(&d.visitor(addr, &h)) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let name = check_name(&l.name).map_err(bad)?;
    if !(8..=128).contains(&l.password.chars().count()) {
        return Err(bad("passwords are 8 to 128 characters"));
    }
    let pass = l.password.clone();
    let hash = d
        .hash_work(move || Argon2::default().hash_password(pass.as_bytes(), &salt()).map(|h| h.to_string()))
        .await
        .ok_or_else(|| ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy: try again in a moment".into()))?
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into()))?;
    let entry = crate::gate::Entry::from_body(&d, &h, l.alpha.clone(), l.birth_month.clone());
    let made = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        // a held name looks taken, so nobody learns whose it is
        if held_by_other(&db, &name, None) {
            Err(ApiError(StatusCode::CONFLICT, "that name is taken".into()))
        } else {
            // the account and the gates' effects (an alpha code's use) stand or fall together
            crate::site::atomically(&db, || match db.execute("INSERT INTO accounts (name, pass, created) VALUES (?1, ?2, ?3)", params![name, hash, now() as i64]) {
                Ok(_) => {
                    let id = db.last_insert_rowid() as u64;
                    crate::gate::admit(&d, &db, &entry, id).map_err(|r| match r {
                        crate::gate::Refused::Code => ApiError(StatusCode::FORBIDDEN, "creating an account needs an alpha code".into()),
                        crate::gate::Refused::Age => ApiError(StatusCode::FORBIDDEN, crate::gate::NO.into()),
                        crate::gate::Refused::Birth => bad("enter your birth month"),
                    })?;
                    d.welcome(&db, id);
                    Ok(id)
                }
                Err(_) => Err(ApiError(StatusCode::CONFLICT, "that name is taken".into())),
            })
        }
    };
    let id = match made {
        Ok(id) => id,
        // the age refusal is remembered, and says nothing about why
        Err(e) if e.1 == crate::gate::NO => return Ok(([(header::SET_COOKIE, crate::gate::refusal_cookie(&d))], e).into_response()),
        Err(e) => return Err(e),
    };
    Ok(([(header::SET_COOKIE, d.session(id))], Json(json!({ "name": name }))).into_response())
}

pub(super) async fn signin(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(l): Json<Login>,
) -> Res<Response> {
    json_only(&h)?;
    let lname: String = l.name.trim().to_lowercase().chars().take(32).collect();
    if d.tried(&d.visitor(addr, &h)) || d.tried(&format!("name:{lname}")) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let row: Option<(i64, String, String)> = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT id, name, pass FROM accounts WHERE name = ?1", params![l.name.trim()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()
        .unwrap_or(None)
    };
    let pass = l.password.clone();
    // check a password even for a name that doesn't exist, so the time taken says nothing
    let stored = row.as_ref().map_or_else(|| d.0.dummy.clone(), |r| r.2.clone());
    let Some(ok) = d
        .hash_work(move || PasswordHash::new(&stored).is_ok_and(|p| Argon2::default().verify_password(pass.as_bytes(), &p).is_ok()))
        .await
    else {
        return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy: try again in a moment".into()));
    };
    match row {
        Some((id, name, _)) if ok => Ok(([(header::SET_COOKIE, d.session(id as u64))], Json(json!({ "name": name }))).into_response()),
        _ => Err(ApiError(StatusCode::UNAUTHORIZED, "wrong name or password".into())),
    }
}

pub(super) async fn signout(State(d): State<Directory>, h: HeaderMap) -> Response {
    if let Some(c) = h.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in c.split(';') {
            if let Some((COOKIE, v)) = part.trim().split_once('=') {
                let _ = d.0.db.lock().unwrap_or_else(|e| e.into_inner()).execute("DELETE FROM sessions WHERE hash = ?1", params![sha(v)]);
            }
        }
    }
    let gone = HeaderValue::from_static("vox_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    ([(header::SET_COOKIE, gone)], Json(json!({}))).into_response()
}

pub(super) async fn me(State(d): State<Directory>, h: HeaderMap) -> Json<Value> {
    let offered = d.offered();
    match d.account_or_device(&h) {
        Some((id, name)) => {
            Json(json!({
                "name": name,
                "character": d.character(id),
                "linked": d.linked(id),
                "sign_in_with": offered,
                "sign_in_through": d.sign_in_through(),
                "rename_after": d.rename_after(id),
                "alpha_gate": d.setting_bool("alpha_gate"),
                "age_gate": d.setting_bool("age_gate"),
                "email_verified": email::verified(&d.0.db.lock().unwrap_or_else(|e| e.into_inner()), id),
                "tag": crate::names::tag_of(&d.0.db.lock().unwrap_or_else(|e| e.into_inner()), id),
                "site_roles": site::roles(&d.0.db.lock().unwrap_or_else(|e| e.into_inner()), id),
            }))
        }
        None => Json(json!({ "name": null, "sign_in_with": offered, "sign_in_through": d.sign_in_through(), "alpha_gate": d.setting_bool("alpha_gate"), "age_gate": d.setting_bool("age_gate") })),
    }
}

#[derive(Deserialize)]
pub(super) struct NewName {
    name: String,
}

/// Changes the signed-in account's name. Capitals only (`sam` to `Sam`) is always allowed and
/// doesn't start the 30 days. A full change is allowed once per `NAME_HOLD`, and the old name is
/// held for the account a week longer than that, so its owner can take it back first (see
/// docs/design/name-change.md).
pub(super) async fn rename(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(n): Json<NewName>,
) -> Res<Json<Value>> {
    json_only(&h)?;
    let (id, _) = d.account(&h).ok_or(ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    if d.tried(&d.visitor(addr, &h)) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let name = check_name(&n.name).map_err(bad)?;
    let fail = || ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into());
    let taken = || ApiError(StatusCode::CONFLICT, "that name is taken".into());
    let at = now();
    {
        // one transaction under the directory lock: "is it free?" and "take it" can't be split
        let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let tx = db.transaction().map_err(|_| fail())?;
        // the current name is read here, not from the session lookup, so two requests at once
        // can't both judge themselves against the same old name
        let (old, renamed): (String, Option<i64>) = tx
            .query_row("SELECT name, renamed FROM accounts WHERE id = ?1", params![id as i64], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| fail())?;
        if name == old {
            drop(tx);
            drop(db);
            return Ok(Json(json!({ "name": name, "rename_after": d.rename_after(id) })));
        }
        // ASCII only, as SQLite's NOCASE: a change that NOCASE sees as a different name (é to É,
        // K to the Kelvin sign) must pay the full price
        let capitals_only = name.eq_ignore_ascii_case(&old);
        if !capitals_only {
            if let Some(t) = renamed {
                let until = t as u64 + NAME_HOLD;
                if until > at {
                    let days = (until - at).div_ceil(86400).max(1);
                    return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, format!("you can change your name again in {days} days")));
                }
            }
            if held_by_other(&tx, &name, Some(id)) {
                return Err(taken());
            }
        }
        // the tag stays if it is free under the new name, else a new one is drawn (ADR 0011); written with the name
        let tag = crate::names::tag_for(&tx, id, &name).ok_or_else(fail)?;
        match tx.execute("UPDATE accounts SET name = ?1, tag = ?3 WHERE id = ?2", params![name, id as i64, tag]) {
            Ok(_) => {}
            Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => return Err(taken()),
            Err(_) => return Err(fail()),
        }
        // the personal workspace carries the account's name (ADR 0012)
        tx.execute(
            "UPDATE workspaces SET name = ?1 WHERE personal = 1 AND id IN (SELECT workspace FROM workspace_members WHERE account = ?2)",
            params![name, id as i64],
        )
        .map_err(|_| fail())?;
        if !capitals_only {
            tx.execute("UPDATE accounts SET renamed = ?1 WHERE id = ?2", params![at as i64, id as i64]).map_err(|_| fail())?;
            tx.execute("DELETE FROM held_names WHERE until <= ?1", params![at as i64]).map_err(|_| fail())?;
            // getting your own old name back ends its hold
            tx.execute("DELETE FROM held_names WHERE name = ?1 AND account = ?2", params![name, id as i64]).map_err(|_| fail())?;
            tx.execute(
                "INSERT OR REPLACE INTO held_names (name, account, until) VALUES (?1, ?2, ?3)",
                params![old, id as i64, (at + NAME_HOLD + NAME_GRACE) as i64],
            )
            .map_err(|_| fail())?;
        }
        tx.commit().map_err(|_| fail())?;
    }
    Ok(Json(json!({ "name": name, "rename_after": d.rename_after(id) })))
}

#[derive(Deserialize)]
pub(super) struct PasswordChange {
    /// The password now. Needed when the account has one; an account made through Steam or Discord has none.
    #[serde(default)]
    current: Option<String>,
    password: String,
}

/// Sets the signed-in account's password, or changes it: `POST /api/password`. Cookie only: a device
/// credential can't reach it (launcher.rs), so a stolen one can't set a password and sign in on the
/// web. An account that has a password must give the current one, checked with the same hash and
/// the same tries limit as sign-in. The new hash is written only while the stored one is still the
/// one checked, so two changes at once can't both win (docs/design/launcher-v2.md, "Signing in from
/// the launcher"). A change also signs out the account's other browser sessions; this one stays.
pub(super) async fn set_password(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(p): Json<PasswordChange>,
) -> Res<Json<Value>> {
    json_only(&h)?;
    let (id, _) = d.account(&h).ok_or(ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    // account() found this cookie, so it is there; its hash keeps this session when the others go
    let token = cookie(&h, COOKIE).ok_or(ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    if d.tried(&d.visitor(addr, &h)) || d.tried(&format!("password:{id}")) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    if !(8..=128).contains(&p.password.chars().count()) {
        return Err(bad("passwords are 8 to 128 characters"));
    }
    let busy = || ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy: try again in a moment".into());
    let fail = || ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into());
    let stored: String = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT pass FROM accounts WHERE id = ?1", params![id as i64], |r| r.get(0)).map_err(|_| fail())?
    };
    if !stored.is_empty() {
        let Some(current) = p.current.clone() else {
            return Err(bad("enter your current password"));
        };
        let check = stored.clone();
        let ok = d
            .hash_work(move || PasswordHash::new(&check).is_ok_and(|x| Argon2::default().verify_password(current.as_bytes(), &x).is_ok()))
            .await
            .ok_or_else(busy)?;
        if !ok {
            return Err(ApiError(StatusCode::UNAUTHORIZED, "your current password is wrong".into()));
        }
    }
    let pass = p.password.clone();
    let hash = d
        .hash_work(move || Argon2::default().hash_password(pass.as_bytes(), &salt()).map(|h| h.to_string()))
        .await
        .ok_or_else(busy)?
        .map_err(|_| fail())?;
    // One transaction: a change that lands also signs out the account's other sessions (a stolen
    // cookie stops working), and a change that loses the race signs nobody out.
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(|_| fail())?;
    let n = tx.execute("UPDATE accounts SET pass = ?1 WHERE id = ?2 AND pass = ?3", params![hash, id as i64, stored]).map_err(|_| fail())?;
    if n == 0 {
        return Err(ApiError(StatusCode::CONFLICT, "your password changed meanwhile: try again".into()));
    }
    tx.execute("DELETE FROM sessions WHERE account = ?1 AND hash != ?2", params![id as i64, sha(&token)]).map_err(|_| fail())?;
    tx.commit().map_err(|_| fail())?;
    Ok(Json(json!({})))
}

pub(super) async fn catalogue(State(d): State<Directory>) -> Json<Value> {
    Json(json!({ "characters": d.0.catalogue.characters, "wardrobe": d.0.catalogue.wardrobe, "body_fit": d.0.catalogue.body_fit }))
}

pub(super) async fn set_character(State(d): State<Directory>, h: HeaderMap, Json(c): Json<Character>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (id, _) = d.who_allowed(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let c = d.0.catalogue.check(&c, &|pack, item, hash, kind| crate::packs::look_slot(&db, pack, item, hash, kind)).map_err(bad)?;
    db.execute(
        "INSERT INTO characters (account, model, wear, updated) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account) DO UPDATE SET model = ?2, wear = ?3, updated = ?4",
        params![id as i64, c.model, serde_json::to_string(&c.wear).unwrap_or_default(), now() as i64],
    )
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "couldn't save".into()))?;
    Ok(Json(json!({ "character": c })))
}

pub(super) async fn token(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    json_only(&h)?;
    let (id, name) = d.account(&h).ok_or(ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    launch_token(&d, id, name)
}

/// A launch token for `id` as `name`, with its character: what `POST /api/token` answers, and
/// what a Steam ticket is exchanged for (`tickets.rs`), so both give the same thing.
pub(super) fn launch_token(d: &Directory, id: u64, name: String) -> Res<Json<Value>> {
    // playing needs a verified email while the site says so (B2)
    crate::email::require(d, id)?;
    let character = d.character(id).ok_or_else(|| bad("make your character first"))?;
    let t = now();
    let claims = Claims { account: id, name: name.clone(), character: character.clone(), issued: t, expires: t + auth::LIFETIME };
    Ok(Json(json!({
        "token": auth::sign(&claims, &d.0.key),
        "expires": claims.expires,
        "name": name,
        "character": character,
        "worlds": d.0.worlds,
    })))
}

pub(super) async fn worlds(State(d): State<Directory>) -> Json<Value> {
    let downloads: Vec<Value> = d.0.downloads.iter().map(|(label, url)| json!({ "label": label, "url": url })).collect();
    // each world with the packs it requires (and `needs_review` if one was rejected since), so a
    // client can fetch them before it goes
    let worlds: Vec<Value> = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        d.0.worlds
            .iter()
            .map(|w| {
                let (packs, review) = packs::required_of(&db, &w.id).unwrap_or_default();
                let mut v = json!(w);
                v["packs"] = json!(packs);
                if review {
                    v["needs_review"] = json!(true);
                }
                v
            })
            .collect()
    };
    // the same sign-in lists /api/me gives: the Worker answers a signed-out /api/me from this copy
    Json(json!({
        "worlds": worlds,
        "downloads": downloads,
        "sign_in_with": d.offered(),
        "sign_in_through": d.sign_in_through(),
    }))
}

/// The protocol the worlds speak and the release this deployment runs, so the launcher knows
/// which client to fetch. `current` is null when the deployment wasn't given `--release`.
pub(super) async fn version(State(d): State<Directory>) -> Json<Value> {
    Json(json!({ "protocol": vox_core::wire::PROTOCOL, "current": d.0.release }))
}

pub(super) async fn key(State(d): State<Directory>) -> String {
    d.public_key()
}
