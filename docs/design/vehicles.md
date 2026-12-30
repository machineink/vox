# Vehicles: the first car (proposed)

Status: proposed, 2026-11-28. Brainstorm bead `vox-hu8`.

The first vehicle in Vox: a drivable fastback muscle car placed in the yard. It proves the
whole path a vehicle needs (model, entering and leaving, physics, the wire, the server's
check, other players seeing it) with one car in one world.

## Decisions

| Question | Decision |
| --- | --- |
| Scope | Model and driving, end to end. |
| Look | A close replica of the 2021+ S550 Mustang Mach 1 the owner photographed: Fighter Jet Gray, black and orange rocker stripe, dark hood and roof stripe, black five-spoke wheels, orange calipers, ducktail spoiler. **No names, badges, emblems or logos** (no "Mustang", "Mach 1", pony, Ford or Brembo marks). |
| Physics | Rigid body (`avian3d`), run only by the driver's client. |
| Authority | The server owns which cars exist and who drives each, and checks every car pose against a vehicle move budget, as `vox-core::moves` does for players. |
| Spawning | Placed by a level; anyone may drive; one driver, no passengers. |
| Model source | `vox-art` prop recipes, body and wheel separate. |
| Networking | Cars are world entities with their own wire messages (the next protocol number). |

### Exception to hard constraint 1 (owner's decision)

Hard constraint 1 (`knowledge/constraints/no-real-likenesses.md`) bans trademarked characters.
The owner chose, on 2026-11-28, a close replica of the S550's shape with every name, badge
and logo removed, knowing that the shape is the maker's trade dress and that vox.fail is
public. To keep that decision cheap to undo, the car's look lives only in its two recipes
(`source/props/car_body.json`, `car_wheel.json`); nothing else depends on the shape, so it
can be redrawn as an original design without touching code. The knowledge note
`decisions/fastback-likeness-exception` records this exception.

Keeping the risk small:
- It is the **Fastback** everywhere: kind `"fastback"`, HUD, help, file names, commits and
  pull requests. Never "Mustang", "Mach 1", "GT" or "Shelby".
- No marks in the model: a plain grille (no pony), plain wheel centre caps, no side
  lettering, plain calipers, plain tail-light bars where the tri-bar lights sit.
- The owner checks the contact sheet against this list before the model bead closes.

## Components

| Unit | Where | Does |
| --- | --- | --- |
| Car model | `source/props/car_body.json`, `source/props/car_wheel.json` | Prop scale (0.10 m voxels, at most 64 a side): body about 48 x 19 x 14 voxels (4.8 x 1.9 x 1.4 m); wheel separate so it can spin and steer. Built into `data/props` by `vox-props`. |
| Vehicle rules | new `crates/vox-core/src/vehicle.rs` | Engine-free. `VehicleKind` (size, seat offset, wheel positions, enter radius 2.5 m), `VehicleState` (position in blocks, rotation quaternion, steer angle, wheel spin), the vehicle move budget (sideways about 35 m/s, rise well under flying, falls fast, two seconds of slack), the empty timer (2 minutes). Validation of a state: all finite, inside the world, rotation near unit length. |
| Wire | `crates/vox-core/src/wire.rs`, `PROTOCOL` bumped to the next free number when built | To server: `Enter { vehicle }`, `Leave`, `VehiclePose { vehicle, state }`, `ResetCar`. To client: `Vehicles(Vec<..>)` on join, `Occupied { vehicle, driver: Option<u32> }`, `VehiclePose { vehicle, state }`, `VehicleReset { vehicle, state }`. Checked decoding; `VehiclePose` is droppable like `Pose`. |
| Level data | `data/levels/yard.json` | A `vehicles` list under the level's `"world"` object (beside `portals`): kind `"fastback"`, spawn position, yaw. Parsed by `vox-core::vehicle::spawns`, and left out of the world's settings JSON. Not a world-entity component (that enum is matched in ten files). |
| Server | new `bins/vox-server/src/vehicles.rs` | Holds the cars; grants `Enter` (in reach, seat free, not already driving); checks and relays `VehiclePose`; frees the seat on `Leave` or disconnect; resets a car to its spawn after 2 minutes empty (only if no player is within 4 m of the spawn) or when it falls out of the world. |
| Client physics | new `crates/vox-world/src/vehicle/` | Driver only: a dynamic chassis with four raycast wheels (spring, damper, grip, steer). Wheels ray-cast with `vox-core::ray` straight against chunk data; the chassis collides with avian voxel colliders for the car's chunk and one ring around it (about 3 x 3 x 2), cached per chunk, rebuilt only when that chunk changes, at most one per frame within the remesh budget. Others: interpolate received poses (about 100 ms buffer), spin and steer wheels from the state. |
| Controls and camera | `crates/vox-world/src/input/`, `client/` | Interact to enter and leave; throttle, brake/reverse, steer, handbrake, reset car, on keyboard and gamepad; a chase camera while driving; the player hidden or seated. |

`avian3d` 0.8 depends on `bevy = "0.20"` (checked in the registry, 2026-11-28). It is used
with `default-features = false` and features `3d`, `f32`, `parry-f32`: no `parallel`, since
code shared with the browser may not use threads. If it fails to build for wasm32, a
hand-written raycast-wheel body in `vox-world` takes its place behind the same interface,
still driver-only. No other new dependency.

## Data flow

1. **Join.** The world sends `Vehicles`. The client spawns each car from the props.
2. **Enter.** Within the enter radius, interact sends `Enter`. The server checks reach
   against the player's last checked position, a free seat, and that the player isn't
   driving; then broadcasts `Occupied { driver: Some }`. Nothing is predicted.
3. **Drive.** The driver's car becomes a dynamic body; input drives the wheels. At 20 Hz the
   client sends `VehiclePose`. The seated player's own `Pose` follows the seat and is
   checked against the car's position, not the walking budget.
4. **Check.** Each `VehiclePose` spends the vehicle budget. A failure answers the driver
   with `VehicleReset { last_good }`: the client puts the body there with no velocity. Good
   poses are relayed by interest distance, as player poses are.
5. **Others** interpolate and animate wheels; no physics. `VehiclePose`, `Occupied` and
   `VehicleReset` go to every other client, as `ToClient::Pose` does today
   (`World::broadcast`, not filtered by distance), so no client keeps a stale car. If poses are
   ever filtered by interest, cars must then send their latest state on coming into range.
6. **Leave.** Interact or disconnect: `Occupied { driver: None }`. The car stays put; the
   player steps out on the driver's side at the first free cell the server checks. While
   seated the player's walking `Moves` is not run (their position is the seat); on leaving,
   the server restarts it at the exit cell (`Moves::start`, which exists) so the first step is not
   corrected back to where they got in.
7. **Portals and atlas edges** are out of scope: `Through` is refused while seated, and the
   client sends no edge crossing while seated. Cars stop at an invisible wall at the
   world's bounds and two blocks inside any atlas edge (`vox-core::vehicle`; the server
   refuses a pose beyond it); the HUD says "Get out to cross".

## Errors and edge cases

- Driver disconnects: seat freed, car left at its last good pose.
- Two `Enter`s at once: the world thread orders them; the first wins, the second gets nothing.
- Flipped or stuck: `ResetCar` sets it upright on the ground at its current x and z, at most
  once in 5 seconds, still under the budget.
- Out of the world: reset to the spawn.
- Every reset first checks the spawn footprint is clear. Built over: the empty-timer reset
  waits for the next timer; a car out of the world goes to the first clear place above the
  spawn (searching up to 16 m), else on top of the highest block there, with a `problem!`.
- A block placed inside a parked car is allowed; the physics pushes the car out when next driven.
- Unstreamed chunks ahead: the car's speed is softly capped near unloaded chunks so it
  cannot fall through.

## Security

- Every `VehicleState` from a client is validated (finite, in bounds, unit rotation) before use.
- Only the current driver's `VehiclePose` is accepted; `Enter`, `Leave` and `ResetCar` are
  rate-limited.
- Each pose is also checked for sense: the car's centre and four wheel points are not in
  solid cells, and a car more than about 1 m above the ground for over 1.5 s gets no rise
  budget (no flying).
- A seated player may not edit blocks or use plots; get out first. So the car moves you no
  more usefully than walking for anyone cheating.
- Repeated budget failures put the player out of the car.
- `--trust-moves` turns the vehicle budget off too (test and automation worlds only).
- Guests may drive, as they may walk. No new HTTP endpoints; the directory is unchanged.

## Testing

- `vox-core`: budget tests (ordinary driving passes, a teleport is refused, a ramp jump is
  allowed, a fall is allowed); wire round trips; NaN, infinite and oversized input refused.
- `vox-server`: `tests/vehicles.rs`: `Enter` contention, relay to a second client, reset
  after the empty timer, seat freed on disconnect, a failed pose answered with `VehicleReset`.
- `vox-world`: a headless physics test (`MinimalPlugins`, fixed timestep) on a small world:
  five seconds of full throttle reaches 15 to 35 m/s, the car climbs a one-block step,
  stops at a wall, and does not roll past 30 degrees. Its limits come from the tuning table.
- `vox-server` also: a car parked out of a client's range is sent when it comes in range;
  a reset with the spawn built over does not put the car inside blocks; a pose inside solid
  blocks is refused.
- `vox-art`: recipe golden tests and prop checks; a contact sheet for the owner to compare
  with the reference photo.
- Client: `cargo check -p vox-client --target wasm32-unknown-unknown`; a manual drive in the
  yard with `tools/dev/play-local.sh`.

## Out of scope

Passengers; several cars per player or summoning; ownership; damage; sound; driving through
portals or atlas edges; editor placement; other vehicle kinds; a general synced-entity channel.

## Stress Test Results: first vehicle

### Resolved Decisions
- Physics dependency: `avian3d` 0.8 supports Bevy 0.20; no default features (no threads).
- Speed-hack risk: poses checked for solid cells and sustained flight; no building or plots while seated.
- Getting out: walking move budget paused while seated, reset at the exit cell.
- Collision cost: wheel rays on chunk data; colliders only for the car's chunk and one ring, cached.
- Branch and protocol: built on its own branch after far-field merges; next free protocol number; model recipes may start now.
- Edges: invisible wall at world bounds and two blocks inside atlas edges; no crossing while seated.
- Stale cars: poses are broadcast to every client, as player poses are (found in `vox-server` while planning), so none goes stale; filtering by interest later must send the latest state on coming into range.
- Trademark: the Fastback name everywhere, no marks in the model, owner checks the contact sheet, okf exception recorded.
- Resets: spawn checked clear first; upward search for a car out of the world.
- Physics tests: a headless avian test of speed, step, wall and roll.

### Changes Made
- All of the above folded into the sections above; protocol number no longer fixed at 13.

### Deferred / Parking Lot
- Driving across atlas tiles and through portals; passengers; car-to-car collisions between
  two drivers (each simulates only its own car, others are kinematic to it).

### Confidence Assessment
- Overall: Medium-high.
- Areas of concern: the feel of avian raycast wheels on quarter-metre steps needs tuning by
  hand; the legal exposure of the replica shape is accepted by the owner, not removed.
