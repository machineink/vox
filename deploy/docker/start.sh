#!/usr/bin/env bash
# The container's start on Cloudflare (docs/design/cloudflare-hosting.md). The disk starts empty
# every time, so:
#   1. write the directory's signing key from VOX_DIRECTORY_KEY (the same key every start, or
#      every sign-in token would stop working);
#   2. restore each database from R2 (the directory's, the bags' and each world's), when R2 has one;
#   3. run Litestream, which streams every change back to R2, with vox-supervise (the directory
#      and vox-host) as its child: when they stop, Litestream syncs once more and stops too.
#
# Needs: VOX_DIRECTORY_KEY, VOX_R2_BUCKET, VOX_R2_ENDPOINT, LITESTREAM_ACCESS_KEY_ID and
# LITESTREAM_SECRET_ACCESS_KEY; the servers' own secrets (VOX_WORLD_SECRET, the Discord and
# Steam ones) pass through. The flags are in /opt/vox/etc/{directory,host}.args.
#
# With VOX_ROLE=host the container is a shard after the first (docs/design/crossings-and-shards.md,
# section 6): it runs vox-host alone, so it needs VOX_DIRECTORY_PUBKEY (the directory's public key,
# 64 hex digits) in place of VOX_DIRECTORY_KEY, restores no directory.db, and reads its worlds
# from host.shard.args.
set -euo pipefail

export VOX_DATA="${VOX_DATA:-/var/lib/vox}"
export VOX_R2_PREFIX="${VOX_R2_PREFIX:-vox}"
ETC="${VOX_ETC:-/opt/vox/etc}"
BIN="${VOX_BIN:-/opt/vox/bin}"
CONFIG="$ETC/litestream.yml"

say() { echo "start: $*"; }
die() { echo "start: $*" >&2; exit 1; }

for v in VOX_R2_BUCKET VOX_R2_ENDPOINT LITESTREAM_ACCESS_KEY_ID LITESTREAM_SECRET_ACCESS_KEY; do
  [ -n "${!v:-}" ] || die "$v isn't set"
done
[[ "$VOX_R2_BUCKET" =~ ^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$ ]] || die "VOX_R2_BUCKET isn't a bucket name"
[[ "$VOX_R2_PREFIX" =~ ^[A-Za-z0-9._-][A-Za-z0-9._/-]{0,99}$ ]] && [[ "$VOX_R2_PREFIX" != *..* ]] \
  || die "VOX_R2_PREFIX may hold letters, digits and . _ / - only"
[[ "$VOX_R2_ENDPOINT" =~ ^https://[A-Za-z0-9.-]+$ ]] || die "VOX_R2_ENDPOINT must be https://<host>"
mkdir -p "$VOX_DATA"

host_args_file="host.args"
if [ "${VOX_ROLE:-}" = host ]; then
  host_args_file="host.shard.args"
elif [ -n "${VOX_ROLE:-}" ]; then
  die "VOX_ROLE may be host, or not set"
fi

# 1. the signing key: the file's exact text, 64 hex digits and a newline. A shard that runs no
# directory is given only the public key, as directory.key.pub, where vox-host reads it.
if [ -n "${VOX_SKIP_KEY:-}" ]; then
  :
elif [ "${VOX_ROLE:-}" = host ]; then
  pubkey="$(printf '%s' "${VOX_DIRECTORY_PUBKEY:-}" | tr -d '[:space:]')"
  [[ "$pubkey" =~ ^[0-9a-f]{64}$ ]] || die "VOX_DIRECTORY_PUBKEY must be the directory's public key's 64 hex digits"
  printf '%s\n' "$pubkey" > "$VOX_DATA/directory.key.pub"
  unset pubkey
  unset VOX_DIRECTORY_KEY # the Worker doesn't send it to a shard; if one came anyway, no server gets it
else
  key="$(printf '%s' "${VOX_DIRECTORY_KEY:-}" | tr -d '[:space:]')"
  [[ "$key" =~ ^[0-9a-f]{64}$ ]] || die "VOX_DIRECTORY_KEY must be the key file's 64 hex digits"
  (umask 077 && printf '%s\n' "$key" > "$VOX_DATA/directory.key")
  unset VOX_DIRECTORY_KEY key # the servers don't need it in their environment
fi

# 2. restore: the directory, the host's bags (bags.db, which every world on the host shares), and
# each world named in host.args (--world <id>@<port>), and each world's tile list
# (atlas-<id>.db, written by vox-host as tiles are made; a planet's tiles, or an atlas's)
# Without bags.db an empty one would start every time, and each account would import its old
# bag again, losing what it has bought, sold or looted since.
names=(directory bags)
if [ "${VOX_ROLE:-}" = host ]; then names=(bags); fi # a shard after the first runs no directory, but holds bags
hosts=()
if [ -f "$ETC/$host_args_file" ]; then
  while IFS= read -r line; do
    if [[ "$line" =~ ^[a-z0-9-]+@[0-9]+$ ]]; then
      hosts+=("${line%@*}")
      names+=("${line%@*}" "atlas-${line%@*}")
    fi
  done < "$ETC/$host_args_file"
fi
# more databases to restore by name (tests): top-level <name>.db only. The tiles in folders
# (atlas-<name>/<i>-<j>.db) are restored in step 2b, from each tile list.
read -ra extra <<<"${VOX_RESTORE_EXTRA:-}"
names+=("${extra[@]}")

# The yard became the planet home (ADR 0008): its landing tile holds the yard as a place made
# from its level, so yard.db is no longer restored or used; its copy stays in R2 as a backup.
# Lanternford then took the yard's place on home: its tiles (atlas-home/37-152 to 41-156) are
# restored as usual, and each lays the city afresh on its first start after the change (the server
# sees its places changed: the edits under the city go, the rest stay).
# The Void became Limbo (ADR 0008, decision 13). Limbo starts new from its own level: the Void's
# saved world (void.db in R2) would bring back its pillars and doorways and none of Limbo's
# settings (a world is seeded once). Its copy stays in R2, untouched, as a backup.

for n in "${names[@]}"; do
  [[ "$n" =~ ^[A-Za-z0-9_-]+$ ]] || die "not a database name: $n"
  db="$VOX_DATA/$n.db"
  if [ -e "$db" ]; then
    say "$n.db is here already; not restoring"
    continue
  fi
  "$BIN/litestream" restore -if-replica-exists -o "$db" \
    "s3://$VOX_R2_BUCKET/$VOX_R2_PREFIX/$n.db?endpoint=$VOX_R2_ENDPOINT" \
    || die "restoring $n.db from R2 failed"
  if [ -e "$db" ]; then say "restored $n.db"; else say "no copy of $n.db in R2 yet: it starts new"; fi
done

# 2b. the tiles made on each world named in host.args: its tile list names the databases in
# atlas-<id>/, and each one is restored when R2 has it. An id from the list is checked before it
# becomes part of a path.
for id in "${hosts[@]}"; do
  list="$VOX_DATA/atlas-$id.db"
  if [ ! -e "$list" ]; then continue; fi
  tiles="$("$BIN/vox-host" --list-tiles "$list")" || die "can't read the tile list $list"
  while IFS= read -r tile; do
    [ -n "$tile" ] || continue
    [[ "$tile" =~ ^atlas-$id-([0-9]+-[0-9]+)$ ]] || die "the tile list $list names a strange tile: $tile"
    rel="${BASH_REMATCH[1]}"
    db="$VOX_DATA/atlas-$id/$rel.db"
    if [ -e "$db" ]; then continue; fi
    mkdir -p "$(dirname "$db")"
    "$BIN/litestream" restore -if-replica-exists -o "$db" \
      "s3://$VOX_R2_BUCKET/$VOX_R2_PREFIX/atlas-$id/$rel.db?endpoint=$VOX_R2_ENDPOINT" \
      || die "restoring atlas-$id/$rel.db from R2 failed"
    if [ -e "$db" ]; then say "restored atlas-$id/$rel.db"; fi
  done <<< "$tiles"
done

# 3. replicate, with the servers as Litestream's child
exec "$BIN/litestream" replicate -config "$CONFIG" -exec "${VOX_EXEC:-$BIN/vox-supervise}"
