// The environment a Durable Object gives its container (docs/design/crossings-and-shards.md,
// section 6). Kept apart from container.ts, which imports the Workers runtime, so a test can
// check it.

/** The Worker's secrets and settings the container needs (set by deploy/cloudflare-setup.sh). */
export const CONTAINER_ENV = [
  "VOX_WORLD_SECRET",
  "VOX_DISCORD_CLIENT_ID",
  "VOX_DISCORD_CLIENT_SECRET",
  "VOX_STEAM_KEY",
  "VOX_GITHUB_TOKEN",
  "VOX_OAUTH_CLIENTS",
  "VOX_OAUTH_RESOURCES",
  "VOX_OAUTH_KEYS",
  "VOX_OAUTH_INTROSPECT",
  "VOX_MCP_SECRET",
  "VOX_MAIL_TOKEN",
  "VOX_MAIL_CLOUDFLARE_ACCOUNT",
  "VOX_MAIL_FROM",
  "VOX_PASSKEY_RP",
  "VOX_DIRECTORY_KEY",
  "LITESTREAM_ACCESS_KEY_ID",
  "LITESTREAM_SECRET_ACCESS_KEY",
  "VOX_R2_BUCKET",
  "VOX_R2_ENDPOINT",
  "VOX_DIRECTORY_PUBKEY",
] as const;
/** The Durable Object's env: what the container is given, and the shard settings that decide how (set in wrangler.jsonc). */
export type ContainerEnv = Partial<Record<(typeof CONTAINER_ENV)[number] | "VOX_SHARDS" | "VOX_SHARD_REGION", string>>;

/**
 * What a shard's container runs vox-host alone with (shard n > 0 of more than one): the world
 * secret, the directory's public key to check tickets, and the R2 settings Litestream needs. Not the
 * directory's signing key, nor the sign-in, mail, passkey or OAuth secrets: no directory runs there.
 */
export const HOST_ONLY_ENV = [
  "VOX_WORLD_SECRET",
  "VOX_DIRECTORY_PUBKEY",
  "LITESTREAM_ACCESS_KEY_ID",
  "LITESTREAM_SECRET_ACCESS_KEY",
  "VOX_R2_BUCKET",
  "VOX_R2_ENDPOINT",
] as const satisfies readonly (typeof CONTAINER_ENV)[number][];

/**
 * The variables for the container of `shard` out of `shards`, whose tiles are `region` on a side.
 * With one shard it is what the single container always had. With more, every container says which
 * shard it is, and one after the first (host only) gets just HOST_ONLY_ENV and its own R2 prefix.
 */
export function containerEnv(env: ContainerEnv, shard: number, shards: number, region: number): Record<string, string> {
  const hostOnly = shard > 0 && shards > 1;
  const out: Record<string, string> = {};
  for (const k of hostOnly ? HOST_ONLY_ENV : CONTAINER_ENV) {
    const v = env[k];
    if (v) out[k] = v;
  }
  if (shards > 1) {
    out.VOX_SHARD = String(shard);
    out.VOX_SHARDS = String(shards);
    out.VOX_SHARD_REGION = String(region);
    if (hostOnly) {
      // a shard's container runs its worlds only, with a Litestream prefix of its own (fresh)
      out.VOX_ROLE = "host";
      out.VOX_R2_PREFIX = `vox-s${shard}`;
    }
  }
  return out;
}
