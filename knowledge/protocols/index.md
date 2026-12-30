Directory: `protocols/`

# Protocol

* [Directory world API (/api/world/*)](directory-world-api.md) - The private /api/world/* routes of the directory that world servers call with the world secret: presence, rules, tickets, portals, packs, quests and editor checks.
* [Launch tokens and tickets](launch-tokens-and-tickets.md) - Ed25519 sign-in tokens, one-use portal tickets, witness tokens and world resume tokens: their lifetimes and what a world server checks.
* [Neighbour link protocol (version 3)](neighbour-link-protocol.md) - The WebSocket link between two neighbouring worlds: a handshake that proves both know the world secret, then edited edge chunks, ghosts, voice, wants and air.
* [OAuth 2.1 server](oauth-server.md) - The OAuth 2.1 authorization server inside vox-directory: endpoints, client kinds, token lifetimes, scopes, and what is still not done.
* [Show relay protocol](show-relay-protocol.md) - How a live Vox Stream show crosses vox-relay: HTTP to register, a WebSocket per host, guest and viewer, and postcard messages marked droppable or reliable.
* [vox:// links](vox-links.md) - The vox:// scheme is owned by the desktop launcher and only finishes a sign-in it started; the client still reads vox://login links given on its command line.
* [World wire protocol (version 22)](world-wire-protocol.md) - The WebSocket messages between a world server and its players, their postcard encoding, the version history up to 22, and the rule for changing them.
