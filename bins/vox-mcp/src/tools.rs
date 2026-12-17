//! The tools (C7a): read-only, each one of the directory's reads for a person, each needing one
//! scope. A tool's arguments are checked here before anything is asked of the directory, which
//! checks them again.

use serde_json::{Map, Value, json};

use crate::{Mcp, bundles};

/// One tool.
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    title: &'static str,
    description: &'static str,
    /// The scope the token must carry.
    pub(crate) scope: &'static str,
    /// The directory's read (`/api/oauth/reads/<read>`).
    read: &'static str,
    /// Whether it changes or removes something.
    destructive: bool,
}

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        name: "whoami",
        title: "Who am I",
        description: "The vox account you are signed in as: its URN, name and name tag.",
        scope: "vox:profile",
        read: "me",
        destructive: false,
    },
    Tool {
        name: "my_workspaces",
        title: "My workspaces",
        description: "The vox workspaces you are a member of, with your roles in each (owner, admin, content_manager, builder).",
        scope: "vox:workspaces.read",
        read: "workspaces",
        destructive: false,
    },
    Tool {
        name: "browse_listings",
        title: "Browse listings",
        description: "Worlds, packs and structures listed on vox that you may see (public, or shared with you, and within your age), featured first, then the newest.",
        scope: "vox:listings.read",
        read: "listings",
        destructive: false,
    },
    Tool {
        name: "my_support_bundles",
        title: "My support bundles",
        description: "The support bundles (crash and performance reports from the launcher or game) you sent while signed in to vox: id, when sent (unix seconds) and size, newest first. They are kept 30 days, at most 20 and 24 MiB.",
        scope: "vox:support.read",
        read: "support_list",
        destructive: false,
    },
    Tool {
        name: "support_bundle",
        title: "Read a support bundle",
        description: "One of your support bundles, analysed: the build and machine, how the last run ended, crash records, frame-time statistics, the capture, and the end of the logs. Give `file` to get one file's text instead (log.txt, journal.jsonl, perf.json, capture.json, crash/<n>.json...).",
        scope: "vox:support.read",
        read: "support_get",
        destructive: false,
    },
    Tool {
        name: "delete_support_bundle",
        title: "Delete a support bundle",
        description: "Deletes one of your support bundles, its record and its bytes, for good.",
        scope: "vox:support.delete",
        read: "support_delete",
        destructive: true,
    },
];

/// Every scope a tool needs, for the metadata and the sign-in challenge.
pub(crate) const SCOPES: &[&str] = &["vox:profile", "vox:workspaces.read", "vox:listings.read", "vox:support.read", "vox:support.delete"];

/// The kinds of listing.
const KINDS: &[&str] = &["world", "pack", "structure"];
/// The most listings a page holds (the directory's own limit).
const PAGE_MOST: u64 = 100;
/// The furthest a page may start.
const OFFSET_MOST: u64 = 100_000;

fn schema(t: &Tool) -> Value {
    if t.name == "browse_listings" {
        json!({
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": KINDS, "description": "Only this kind of listing." },
                "limit": { "type": "integer", "minimum": 1, "maximum": PAGE_MOST, "description": "How many, at most (50 if not given)." },
                "offset": { "type": "integer", "minimum": 0, "maximum": OFFSET_MOST, "description": "How many to skip, for the next page." },
            },
            "additionalProperties": false,
        })
    } else if matches!(t.name, "support_bundle" | "delete_support_bundle") {
        let mut p = json!({ "id": { "type": "string", "pattern": "^S-[0-9A-HJKMNP-TV-Z]{8}$", "description": "The bundle's id, from my_support_bundles." } });
        if t.name == "support_bundle" {
            p["file"] = json!({ "type": "string", "description": "A file of the bundle to read as text (its last 64 KiB), instead of the analysis." });
        }
        json!({ "type": "object", "properties": p, "required": ["id"], "additionalProperties": false })
    } else {
        json!({ "type": "object", "properties": {}, "additionalProperties": false })
    }
}

/// The `tools/list` entries.
pub(crate) fn list() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": schema(t),
                "annotations": { "title": t.title, "readOnlyHint": !t.destructive, "destructiveHint": t.destructive, "idempotentHint": true, "openWorldHint": false },
            })
        })
        .collect()
}

pub(crate) fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

/// Why a call failed.
pub(crate) enum Fail {
    /// The arguments are wrong: told to the model, so it can try again.
    Arguments(String),
    /// The token is no longer live (signed out, revoked): sign in again.
    Token,
    /// The token lacks this scope.
    Scope(String),
    /// The directory said no, or can't be reached; this says why, for the person.
    Said(String),
}

/// The form fields for a call's arguments, checked.
fn fields(t: &Tool, args: &Map<String, Value>) -> Result<Vec<(&'static str, String)>, Fail> {
    let allowed: &[&str] = match t.name {
        "browse_listings" => &["kind", "limit", "offset"],
        "support_bundle" => &["id", "file"],
        "delete_support_bundle" => &["id"],
        _ => &[],
    };
    if let Some(k) = args.keys().find(|k| !allowed.contains(&k.as_str())) {
        let k: String = k.chars().take(40).collect();
        return Err(Fail::Arguments(format!("{} takes no argument named {k:?}", t.name)));
    }
    let mut out = vec![];
    if let Some(kind) = args.get("kind") {
        match kind.as_str() {
            Some(k) if KINDS.contains(&k) => out.push(("kind", k.to_string())),
            _ => return Err(Fail::Arguments(format!("kind is one of {}", KINDS.join(", ")))),
        }
    }
    for (name, least, most) in [("limit", 1, PAGE_MOST), ("offset", 0, OFFSET_MOST)] {
        if let Some(v) = args.get(name) {
            match v.as_u64() {
                Some(n) if (least..=most).contains(&n) => out.push((name, n.to_string())),
                _ => return Err(Fail::Arguments(format!("{name} is a whole number from {least} to {most}"))),
            }
        }
    }
    Ok(out)
}

/// The longest answer read from the directory.
const ANSWER_MOST: usize = 2 * 1024 * 1024;

/// Runs a tool for the token's person: one of the directory's reads, with this server's secret.
pub(crate) async fn call(m: &Mcp, t: &Tool, token: &str, args: &Map<String, Value>) -> Result<Value, Fail> {
    match t.name {
        "my_support_bundles" => {
            fields(t, args)?;
            bundles::list(m, token).await
        }
        "support_bundle" => {
            fields(t, args)?;
            bundles::get(m, token, args).await
        }
        "delete_support_bundle" => {
            fields(t, args)?;
            bundles::delete(m, token, args).await
        }
        _ => read(m, t.read, token, fields(t, args)?).await,
    }
}

/// One of the directory's reads for a person (`/api/oauth/reads/<what>`), with these form fields.
pub(crate) async fn read(m: &Mcp, what: &str, token: &str, mut form: Vec<(&'static str, String)>) -> Result<Value, Fail> {
    let scope = TOOLS.iter().find(|t| t.read == what).map_or("vox:profile", |t| t.scope);
    form.push(("token", token.to_string()));
    let url = format!("{}/api/oauth/reads/{}", m.directory(), what);
    let r = m.0.http.post(url).bearer_auth(&m.0.cfg.secret).form(&form).send().await.map_err(|e| {
        tracing::warn!("can't reach the directory: {}", e.without_url());
        Fail::Said("vox.directory can't be reached just now; try again shortly".into())
    })?;
    let status = r.status().as_u16();
    let body = r.bytes().await.map_err(|_| Fail::Said("vox.directory's answer was cut off; try again".into()))?;
    if body.len() > ANSWER_MOST {
        return Err(Fail::Said("vox.directory's answer was too long".into()));
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    match status {
        200 => Ok(v),
        401 if v["error"] == "invalid_token" => Err(Fail::Token),
        // only a scope this server knows goes into its challenge header
        403 if v["error"] == "insufficient_scope" => Err(Fail::Scope(v["scope"].as_str().filter(|s| SCOPES.contains(s)).unwrap_or(scope).to_string())),
        429 => Err(Fail::Said("too many requests for now; wait a few minutes".into())),
        401 => {
            // the directory doesn't know this server's secret: the operators' setup, not the person's
            tracing::error!("the directory refused this server's secret: check VOX_OAUTH_INTROSPECT");
            Err(Fail::Said("this server isn't set up to read from vox.directory".into()))
        }
        _ => {
            let why = v["error_description"].as_str().unwrap_or("vox.directory couldn't answer");
            Err(Fail::Said(why.chars().take(300).collect()))
        }
    }
}
