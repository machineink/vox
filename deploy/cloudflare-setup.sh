#!/usr/bin/env bash
# Sets up vox.fail's Cloudflare side with the cf command line (signed in with `cf auth login`), for
# the servers in a Cloudflare Container behind the edge Worker (docs/design/cloudflare-hosting.md):
# the zone settings, the cache and www redirect rules, the DNS records, the R2 buckets (the one the
# databases are streamed to, the two for signed packs, and the symbol store), and the Worker's secrets. It also
# takes away the old tunnel "vox".
# Safe to run again: each step checks what's there first, a secret already set is left as it is
# (a new directory key would sign everyone out), and it stops rather than replace a DNS record it
# doesn't expect.
#
#   deploy/cloudflare-setup.sh
#   VOX_DISCORD_CLIENT_ID=… VOX_DISCORD_CLIENT_SECRET=… VOX_STEAM_KEY=… VOX_GITHUB_TOKEN=… deploy/cloudflare-setup.sh
#                         also sets (or replaces) the sign-in sites' secrets and the
#                         token the site's Report / Suggest form files GitHub issues with
#   VOX_OAUTH_CLIENTS="$(cat clients.json)" VOX_OAUTH_RESOURCES="https://api.example/v1" deploy/cloudflare-setup.sh
#                         also sets (or replaces) the apps that sign in with vox.directory and the
#                         APIs their tokens may be for (ADR 0015); kept as secrets, out of the repository
#   VOX_OAUTH_KEYS="seed <64 hex>" deploy/cloudflare-setup.sh
#                         sets the access tokens' signing keys, for a rotation (deploy/README.md)
#   VOX_OAUTH_INTROSPECT='{"https://api.example/v1": "<sha256 hex>"}' deploy/cloudflare-setup.sh
#                         sets the APIs that may introspect tokens, by their secrets' SHA-256 (deploy/README.md)
#   VOX_MAIL_TOKEN=… VOX_MAIL_CLOUDFLARE_ACCOUNT=<account id> VOX_MAIL_FROM=verify@vox.directory deploy/cloudflare-setup.sh
#                         sets the verification mail's sender, Cloudflare Email Service (deploy/README.md)
#   VOX_PASSKEY_RP=vox.directory deploy/cloudflare-setup.sh
#                         turns passkeys on for that relying party id, for good (deploy/README.md, "Passkeys")
#
# The Worker (apps/edge, vox-edge) must exist: secrets belong to it. Secrets go to Cloudflare from
# a private temporary file, never a command line, and are never printed.
set -euo pipefail

ZONE_NAME=vox.fail
# the directory's own name (B1a, ADR 0019): a zone in the same account, answered by the same Worker
DIRECTORY_ZONE=vox.directory
TUNNEL_NAME=vox # retired: deleted if it's still there
WORKER=vox-edge
BUCKET=vox-data
# signed packs (docs/design/signed-packs.md, R7): the packs are served by the edge Worker, whose
# PACKS binding in apps/edge/wrangler.jsonc names the same bucket; the originals are never served.
PACKS_BUCKET="${VOX_PACKS_BUCKET:-vox-packs}"
ORIGINALS_BUCKET="${VOX_ORIGINALS_BUCKET:-vox-originals}"
SUPPORT_BUCKET=vox-support
# the debug info of each build (steam.yml uploads it under <commit>/<target>/; symbolicate.sh reads it)
SYMBOLS_BUCKET=vox-symbols
CF="${CF:-cf}"
command -v "$CF" >/dev/null || CF="$HOME/.bun/bin/cf"
command -v "$CF" >/dev/null || { echo "needs the cf command line"; exit 1; }
cd /tmp # cf reads the nearest cloudflare.config.ts; this script needs none

log() { echo "cloudflare-setup: $*"; }
# checked here, before the first change (the zone and DNS below): a bad name stops the run at once
case "$PACKS_BUCKET$ORIGINALS_BUCKET" in *[!a-z0-9-]*) log "bucket names are lower-case letters, digits and -"; exit 1 ;; esac

# cf prints an optional "result_info: ..." line, then JSON. Evaluate a Python expression on it
# (always a fixed expression written in this script, never text from the API).
q() {
  python3 -I -c '
import json, sys
raw = "\n".join(l for l in sys.stdin.read().splitlines() if not l.startswith("result_info:"))
i = min([x for x in (raw.find("{"), raw.find("[")) if x >= 0] or [0])
d = json.loads(raw[i:])
rows = d.get("result", d) if isinstance(d, dict) else d
print(eval(sys.argv[1]))' "$1"
}

ZONE_ID="$("$CF" zones list --name "$ZONE_NAME" | q 'rows[0]["id"]')"
ACCOUNT_ID="$("$CF" zones list --name "$ZONE_NAME" | q 'rows[0]["account"]["id"]')"
export CLOUDFLARE_ACCOUNT_ID="$ACCOUNT_ID"
log "zone $ZONE_NAME"

# ---- zone settings (deploy/README.md, "In the Cloudflare dashboard")
setting() { # name value [zone]
  "$CF" zones settings edit "$1" --zone "${3:-$ZONE_NAME}" --body "{\"value\":\"$2\"}" >/dev/null
  log "setting $1 = $2${3:+ on $3}"
}
setting always_use_https on
setting websockets on
setting rocket_loader off      # rewrites the pages' scripts, which their content policy blocks
setting email_obfuscation off  # same

# ---- rules: cache the game's big files; www.vox.fail -> vox.fail
"$CF" rulesets entrypoint update http_request_cache_settings --zone "$ZONE_NAME" --body '{
  "rules": [{
    "description": "Cache the browser client and game files (the directory marks them five minutes)",
    "expression": "(starts_with(http.request.uri.path, \"/pkg/\") or starts_with(http.request.uri.path, \"/assets/\") or starts_with(http.request.uri.path, \"/data/\"))",
    "action": "set_cache_settings",
    "action_parameters": {"cache": true, "edge_ttl": {"mode": "respect_origin"}}
  }]}' >/dev/null
log "cache rule: /pkg/, /assets/, /data/"
"$CF" rulesets entrypoint update http_request_dynamic_redirect --zone "$ZONE_NAME" --body '{
  "rules": [{
    "description": "www.vox.fail to vox.fail",
    "expression": "(http.host eq \"www.vox.fail\")",
    "action": "redirect",
    "action_parameters": {"from_value": {"status_code": 301, "preserve_query_string": true,
      "target_url": {"expression": "concat(\"https://vox.fail\", http.request.uri.path)"}}}
  }]}' >/dev/null
log "redirect rule: www.$ZONE_NAME -> $ZONE_NAME"

# ---- the old tunnel: the Worker answers everything now
TUNNEL_ID="$("$CF" tunnels list --name "$TUNNEL_NAME" --is-deleted false | q 'rows[0]["id"] if rows else ""')"

# ---- DNS: vox.fail and www.vox.fail point nowhere, proxied: the Worker on vox.fail/* answers
# everything, and the redirect rule answers www
record() { # name [zone] -> "type content id" of its one record, "" for none, MANY for more
  "$CF" dns records list --zone "${2:-$ZONE_NAME}" --name-exact "$1" \
    | q '"" if not rows else (" ".join([rows[0]["type"], rows[0]["content"], rows[0]["id"]]) if len(rows) == 1 else "MANY")'
}
placeholder() { # name comment [zone]
  "$CF" dns records create --zone "${3:-$ZONE_NAME}" --body "{\"type\":\"AAAA\",\"name\":\"$1\",\"content\":\"100::\",\"proxied\":true,\"ttl\":1,\"comment\":\"$2\"}" >/dev/null
}
read -r type content id <<<"$(record "$ZONE_NAME")" || true
if [ "${type:-}" = AAAA ] && [ "$content" = "100::" ]; then
  log "$ZONE_NAME already points at the Worker"
else
  if [ "${type:-}" = CNAME ] && [ -n "$TUNNEL_ID" ] && [ "$content" = "$TUNNEL_ID.cfargotunnel.com" ]; then
    "$CF" dns records delete "$id" --zone "$ZONE_NAME" --force >/dev/null
    log "removed $ZONE_NAME -> tunnel $TUNNEL_NAME"
  elif [ -n "${type:-}" ]; then
    log "$ZONE_NAME has another record (${type} ${content}); not touching it"; exit 1
  fi
  placeholder "$ZONE_NAME" "For the vox-edge Worker, which answers vox.fail"
  log "$ZONE_NAME -> proxied placeholder (the Worker answers)"
fi
if [ -n "$TUNNEL_ID" ]; then
  "$CF" tunnels delete "$TUNNEL_ID" --force >/dev/null
  log "deleted the tunnel $TUNNEL_NAME ($TUNNEL_ID)"
fi
read -r type content id <<<"$(record "www.$ZONE_NAME")" || true
if [ -z "${type:-}" ]; then
  placeholder "www.$ZONE_NAME" "Only for the www redirect rule"
  log "www.$ZONE_NAME -> proxied placeholder (for the redirect)"
else
  log "www.$ZONE_NAME has a record already ($type $content)"
fi

# ---- vox.directory (B1a): the same settings, and a proxied placeholder so the Worker's route on
# vox.directory/* (apps/edge/wrangler.jsonc) answers. Nothing is served differently there until
# B1c moves --public-url (deploy/README.md, "Moving the issuer to vox.directory").
DIRECTORY_ACCOUNT="$("$CF" zones list --name "$DIRECTORY_ZONE" | q 'rows[0]["account"]["id"] if rows else ""')"
if [ "$DIRECTORY_ACCOUNT" != "$ACCOUNT_ID" ]; then
  log "$DIRECTORY_ZONE isn't a zone in $ZONE_NAME's account: add it there, then run this again"; exit 1
fi
setting always_use_https on "$DIRECTORY_ZONE"
setting websockets on "$DIRECTORY_ZONE"
setting rocket_loader off "$DIRECTORY_ZONE"
setting email_obfuscation off "$DIRECTORY_ZONE"
read -r type content id <<<"$(record "$DIRECTORY_ZONE" "$DIRECTORY_ZONE")" || true
if [ "${type:-}" = AAAA ] && [ "$content" = "100::" ]; then
  log "$DIRECTORY_ZONE already points at the Worker"
elif [ -z "${type:-}" ]; then
  placeholder "$DIRECTORY_ZONE" "For the vox-edge Worker, which answers vox.directory" "$DIRECTORY_ZONE"
  log "$DIRECTORY_ZONE -> proxied placeholder (the Worker answers)"
else
  log "$DIRECTORY_ZONE has another record (${type} ${content}); not touching it"; exit 1
fi

# ---- R2: where Litestream streams the databases, the launcher's downloads (apps/edge serves them
# under /dl/; docs/design/launcher.md) and the two signed-pack buckets. The script gives none of
# them a public URL, so all stay private to the account (the Worker reaches DL and the packs through
# its bindings, so a deploy fails until they exist). The bucket names were checked before any change.
DL_BUCKET=vox-dl
r2_bucket() { # name: created unless it's there
  if [ "$("$CF" r2 buckets list | q '[b["name"] for b in (rows.get("buckets", []) if isinstance(rows, dict) else rows)]' | grep -c "'$1'")" = 0 ]; then
    "$CF" r2 buckets create --body "{\"name\":\"$1\"}" >/dev/null
    log "R2 bucket $1 created"
  else
    log "R2 bucket $1 exists"
  fi
}
r2_bucket "$DL_BUCKET"
r2_bucket "$BUCKET"
r2_bucket "$PACKS_BUCKET"
r2_bucket "$ORIGINALS_BUCKET"
# the support bundles (docs/design/support-bundles.md section 6): private, written by the Worker
# (SUPPORT in apps/edge/wrangler.jsonc), read only by a moderator through its GET; kept 30 days
# (docs/help/privacy.md). The rule replaces the bucket's rules, so running this again changes nothing.
r2_bucket "$SUPPORT_BUCKET"
"$CF" r2 buckets lifecycle update "$SUPPORT_BUCKET" -f --rules '[{"id":"expire-30-days","enabled":true,"conditions":{"prefix":""},"deleteObjectsTransition":{"condition":{"type":"Age","maxAge":2592000}}}]'
"$CF" r2 buckets lifecycle get "$SUPPORT_BUCKET"
log "R2 bucket $SUPPORT_BUCKET keeps its bundles 30 days"

# The symbol store is private like the rest (no public URL, no rule for it here). It has no lifecycle
# rule, so its files stay until someone deletes them; docs/design/support-bundles.md, section 7.
r2_bucket "$SYMBOLS_BUCKET"

# ---- the Worker's secrets (read by the container, apps/edge/src/container.ts)
HAVE="$("$CF" workers secrets list --worker "$WORKER" | q '" ".join(r["name"] for r in rows)')"
has() { [[ " $HAVE " == *" $1 "* ]]; }
put() { # name; the value on stdin, sent from a private file and removed
  python3 -I -c 'import json, sys; print(json.dumps({"name": sys.argv[1], "text": sys.stdin.read().strip(), "type": "secret_text"}))' "$1" \
    > "$TMP/body.json"
  "$CF" workers secrets update "$1" --worker "$WORKER" --body "@$TMP/body.json" >/dev/null
  rm -f "$TMP/body.json"
  log "secret $1 set"
}
# one private folder for every temporary file, removed however the script ends
TMP="$(umask 077 && mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
(umask 077
  # The directory's public key, for the shards after the first (VOX_ROLE=host in start.sh: they run
  # no directory, so they verify sign-in tokens with this). It is the Ed25519 key of the 64-hex-digit
  # seed in VOX_DIRECTORY_KEY, as vox-directory writes it to directory.key.pub: the seed wrapped as a
  # PKCS#8 key, whose public half openssl prints as hex. A key set in an earlier run can't be read
  # back from Cloudflare, so for that one, pass it again as VOX_DIRECTORY_KEY in the environment (it
  # is only read to make the public key); otherwise VOX_DIRECTORY_PUBKEY has to be set by hand.
  public_key_of() { # the seed's 64 hex digits as $1 -> the public key's 64 hex digits
    printf '302e020100300506032b657004220420%s' "$1" \
      | python3 -I -c 'import binascii, sys; sys.stdout.buffer.write(binascii.unhexlify(sys.stdin.read()))' \
      | openssl pkey -inform DER -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'
  }
  if ! has VOX_DIRECTORY_KEY; then
    directory_key="$(openssl rand -hex 32)"
    printf '%s' "$directory_key" | put VOX_DIRECTORY_KEY
  else
    directory_key="$(printf '%s' "${VOX_DIRECTORY_KEY:-}" | tr -d '[:space:]')"
  fi
  if has VOX_DIRECTORY_PUBKEY; then
    :
  elif [[ "$directory_key" =~ ^[0-9a-f]{64}$ ]]; then
    public_key_of "$directory_key" | put VOX_DIRECTORY_PUBKEY
  else
    log "VOX_DIRECTORY_PUBKEY isn't set: pass VOX_DIRECTORY_KEY in the environment to derive it (the shards after the first need it)"
  fi
  unset directory_key
  has VOX_WORLD_SECRET || openssl rand -hex 32 | put VOX_WORLD_SECRET
  for s in VOX_DISCORD_CLIENT_ID VOX_DISCORD_CLIENT_SECRET VOX_STEAM_KEY VOX_GITHUB_TOKEN VOX_OAUTH_CLIENTS VOX_OAUTH_RESOURCES VOX_OAUTH_KEYS VOX_OAUTH_INTROSPECT VOX_MCP_SECRET VOX_MAIL_TOKEN VOX_MAIL_CLOUDFLARE_ACCOUNT VOX_MAIL_FROM VOX_PASSKEY_RP; do
    if [ -n "${!s:-}" ]; then printf '%s' "${!s}" | put "$s"; elif ! has "$s"; then log "$s isn't set: pass it in the environment to set it"; fi
  done
  # Litestream's R2 keys: a token that can read and write this bucket only. Its id is the S3
  # access key and the SHA-256 of its value the secret key.
  if ! has LITESTREAM_ACCESS_KEY_ID || ! has LITESTREAM_SECRET_ACCESS_KEY; then
    body='{"name":"vox-data (Litestream in the vox-edge container)","policies":[{"effect":"allow","resources":{"com.cloudflare.edge.r2.bucket.'"$ACCOUNT_ID"'_default_'"$BUCKET"'":"*"},"permission_groups":[{"id":"2efd5506f9c8494dacb1fa10a3e7d5b6"},{"id":"6a018a9f2fc74eb6b293b0c548f38b39"}]}]}'
    # both keys are in hand before either is sent, so a failure can't leave one set without
    # the other (a re-run would make a second token)
    keys="$TMP/r2-keys"
    "$CF" accounts tokens create --body "$body" | python3 -I -c '
import hashlib, json, sys
raw = sys.stdin.read(); d = json.loads(raw[raw.find("{"):]); r = d.get("result") or d
if not (r.get("id") and r.get("value")): sys.exit("cloudflare-setup: making the R2 token failed")
print(r["id"]); print(hashlib.sha256(r["value"].encode()).hexdigest())' > "$keys"
    [ "$(wc -l < "$keys")" = 2 ] || { log "making the R2 token gave no keys"; exit 1; }
    sed -n 2p "$keys" | put LITESTREAM_SECRET_ACCESS_KEY
    sed -n 1p "$keys" | put LITESTREAM_ACCESS_KEY_ID
    log "R2 token for $BUCKET made (Workers R2 Storage Bucket Item Read and Write on it only)"
  fi
)

log "done"
