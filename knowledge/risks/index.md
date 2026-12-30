Directory: `risks/`

# Risk

* [A holder of the world secret can mint Authority](risk-world-secret-can-mint.md) - Any holder of the shared world secret can get a ticket to enter a world as any account, and can send false reports that create Authority for existing accounts within daily caps.
* [A sign-in token is valid on every world](risk-token-valid-on-every-world.md) - The day-long sign-in token names no world, so any world server that receives it could replay it on another world of the same directory until it expires.
* [Default hotkeys can steal AltGr characters](risk-altgr-hotkeys.md) - Vox Stream's default global hotkeys all use Ctrl+Alt, which is AltGr on many European keyboards, so they can swallow characters the streamer is typing.
* [Generated ground must be identical on every machine](risk-generation-must-match-everywhere.md) - Planet ground is generated, not stored, so every machine must produce the same blocks; the WebAssembly check is manual and ARM64 is not checked, and M2 relies on it more.
* [Planet edits may not be backed up](risk-planet-edits-not-backed-up.md) - Edits on planet tiles are meant to be streamed to R2 and restored at start, but no record shows a tile ever restored in production, and an old check found no tile backup.
* [Production player caps are estimates](risk-player-caps-unmeasured.md) - vox.fail caps each world at 24 players and 20 watchers, numbers estimated from the code; load tests since were on one development machine, never on the production container.
* [Server movement is unproven on the live site](risk-live-movement-unproven.md) - The server has decided player movement by default since 0.9.0, but it has only been tested on local machines, never by a signed-in person on the live site.
* [The ask page may trust a spoofed address](risk-ask-page-forwarded-address.md) - Vox Stream's viewer question page trusts the first X-Forwarded-For entry from a local proxy, so behind a non-Cloudflare tunnel a viewer can fake an address and dodge rate limits.
* [The edge Worker refuses Vox Stream's downloads](risk-vox-stream-downloads-refused.md) - The launcher looks for Vox Stream under /dl/stream/, but the edge Worker's list of allowed download names has no stream/ entry, so those requests would get 404.
* [The Warden may be missing on vox.fail](risk-no-warden-on-vox-fail.md) - vox.fail's landing tile probably took the yard's agents before the Warden existed, and takes them only once, so the quest giver may be missing there. Not checked on the live site.
* [Windows builds are not code-signed](risk-unsigned-windows-builds.md) - Windows programs and installers carry no Authenticode signature, so SmartScreen may warn players; downloads can still be checked with cosign and attestations.
