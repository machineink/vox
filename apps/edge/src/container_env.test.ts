import { describe, expect, test } from "bun:test";
import { CONTAINER_ENV, HOST_ONLY_ENV, containerEnv, type ContainerEnv } from "./container_env";

const full: ContainerEnv = Object.fromEntries(CONTAINER_ENV.map((k) => [k, `value-of-${k}`]));
const SECRETS_FOR_THE_DIRECTORY = [
  "VOX_DIRECTORY_KEY",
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
];

describe("containerEnv", () => {
  test("a shard after the first gets no directory key and none of the directory's secrets", () => {
    const env = containerEnv(full, 2, 4, 16);
    for (const k of SECRETS_FOR_THE_DIRECTORY) expect(k in env).toBe(false);
    expect(Object.keys(env).sort()).toEqual(
      [...HOST_ONLY_ENV, "VOX_SHARD", "VOX_SHARDS", "VOX_SHARD_REGION", "VOX_ROLE", "VOX_R2_PREFIX"].sort(),
    );
    expect(env.VOX_ROLE).toBe("host");
    expect(env.VOX_R2_PREFIX).toBe("vox-s2");
    expect(env.VOX_SHARD).toBe("2");
    expect(env.VOX_SHARDS).toBe("4");
    expect(env.VOX_SHARD_REGION).toBe("16");
    expect(env.VOX_DIRECTORY_PUBKEY).toBe("value-of-VOX_DIRECTORY_PUBKEY");
  });

  test("shard 0 of several has everything, and says which shard it is, with no host role", () => {
    const env = containerEnv(full, 0, 4, 8);
    for (const k of CONTAINER_ENV) expect(env[k]).toBe(`value-of-${k}`);
    expect(env.VOX_SHARD).toBe("0");
    expect(env.VOX_SHARDS).toBe("4");
    expect(env.VOX_SHARD_REGION).toBe("8");
    expect("VOX_ROLE" in env).toBe(false);
    expect("VOX_R2_PREFIX" in env).toBe(false);
  });

  test("with one shard the environment is what the single container always had", () => {
    const env = containerEnv({ ...full, VOX_SHARDS: "1", VOX_SHARD_REGION: "16" }, 0, 1, 16);
    expect(Object.keys(env).sort()).toEqual([...CONTAINER_ENV].sort());
  });

  test("unset variables are left out", () => {
    expect(containerEnv({ VOX_WORLD_SECRET: "s" }, 1, 2, 16)).toEqual({
      VOX_WORLD_SECRET: "s",
      VOX_SHARD: "1",
      VOX_SHARDS: "2",
      VOX_SHARD_REGION: "16",
      VOX_ROLE: "host",
      VOX_R2_PREFIX: "vox-s1",
    });
  });
});
