use super::*;
use crate::packs::tests::{FakeNet, cave_stone};
use crate::packs::{DiskStore, Want};
use vox_core::wire::{PackRef, PackSource};

struct Rig {
    w: WorldClient,
    blocks: crate::blocks::Blocks,
    images: Assets<Image>,
    mats: Assets<StandardMaterial>,
    block_mats: Assets<crate::blocks::BlockMaterial>,
    water_mats: Assets<crate::blocks::WaterMaterial>,
    net: FakeNet,
    store: DiskStore,
}

fn rig(name: &str, served: std::collections::HashMap<String, Vec<u8>>) -> Rig {
    // the loader's URLs are under the directory these tests give
    crate::packs::set_directory("https://dir");
    let dir = std::env::temp_dir().join(format!("vox-packs-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let blocks = crate::blocks::Blocks {
        palette: None,
        rects: HashMap::new(),
        // the game's own material index, as `setup` reads it: a material's face is no tile file
        materials: crate::blocks::read_index(&crate::files::base()),
        arrays: crate::blocks::Arrays::default(),
        tables: None,
        solid: Handle::default(),
        glass: Handle::default(),
        world_solid: Handle::default(),
        water: Handle::default(),
        flame: Handle::default(),
        status: String::new(),
        sources: crate::blocks::TileSources::base_only(),
        generation: 0,
    };
    Rig {
        w: WorldClient::new(Some("ws://a.test/w/1/ws".into()), "me".into()),
        blocks,
        images: Assets::default(),
        mats: Assets::default(),
        block_mats: Assets::default(),
        water_mats: Assets::default(),
        net: FakeNet { files: served, ..Default::default() },
        store: DiskStore(dir),
    }
}

impl Rig {
    /// A frame of `pack_step`.
    fn step(&mut self) {
        self.w.pack_step(&mut self.net, &mut self.store, &mut self.blocks, &mut self.images, &mut self.mats, &mut self.block_mats, &mut self.water_mats);
    }

    /// Frames until the load is over (or it is clear it will not be).
    fn run(&mut self) {
        for _ in 0..40 {
            self.step();
            if self.w.pack_job.is_none() {
                return;
            }
        }
        panic!("the load never ended");
    }
}

fn refs(hash: &str) -> Vec<PackRef> {
    vec![PackRef { id: "cave-stone".into(), version: "1.0.0".into(), blake3: hash.into(), offset: 2048, count: 2 }]
}

fn join(r: &mut Rig, hash: &str) {
    let required = refs(hash);
    r.w.start_pack_job(required.iter().map(Want::from).collect(), Then::Join(required));
}

#[test]
fn a_good_pack_builds_the_blocks_before_anything_else_is_taken_in() {
    let (hash, served) = cave_stone();
    let mut r = rig("good", served);
    join(&mut r, &hash);
    assert!(r.w.packs_wait(), "the link's messages are held back while the packs load");
    for _ in 0..40 {
        r.step();
        // the atlas is not rebuilt until every file is checked: nothing can mesh before it
        assert!(r.blocks.generation == 0 || !r.w.packs_wait());
        if !r.w.packs_wait() {
            break;
        }
    }
    assert!(!r.w.packs_wait());
    assert_eq!(r.blocks.generation, 1, "the blocks were rebuilt once");
    assert_eq!(r.blocks.palette.as_ref().unwrap().id("cave-stone:rock"), Some(2048));
    assert_eq!(r.w.block_name(2048), "cave-stone:rock");
    assert_eq!(r.w.block_span(), 2302);
    assert!(r.w.pack_active.is_some());
    assert!(r.store.0.join(&hash).join("blocks/tiles/rock.png").exists(), "kept for next time");
    // leaving for a world with no packs: the base set comes back
    r.w.pack_stale = true;
    r.w.start_pack_job(Vec::new(), Then::Base);
    assert!(r.w.packs_wait());
    r.run();
    assert_eq!(r.blocks.generation, 2);
    assert!(r.blocks.palette.as_ref().unwrap().id("cave-stone:rock").is_none());
    assert!(r.w.pack_active.is_none());
    let _ = std::fs::remove_dir_all(&r.store.0);
}

#[test]
fn a_pack_with_the_wrong_blake3_refuses_the_world() {
    let (hash, served) = cave_stone();
    let mut r = rig("bad-hash", served);
    // the world names another hash than the file the directory has under that name
    let other = "0".repeat(64);
    let mut moved = std::collections::HashMap::new();
    for (u, b) in &r.net.files {
        moved.insert(u.replace(&hash, &other), b.clone());
    }
    r.net.files = moved;
    join(&mut r, &other);
    r.run();
    assert!(r.w.status.contains("cave-stone") && r.w.status.contains("hash"), "{}", r.w.status);
    assert!(r.w.link.is_none() && !r.w.ready);
    assert_eq!(r.blocks.generation, 0, "nothing was built");
    assert!(r.w.notice.is_some(), "the player is told");
}

#[test]
fn a_file_with_the_wrong_sha256_refuses_the_world() {
    let (hash, mut served) = cave_stone();
    served.get_mut(&format!("https://dir/api/packs/{hash}/files/blocks.json")).unwrap()[3] = b'x';
    let mut r = rig("bad-sha", served);
    join(&mut r, &hash);
    r.run();
    assert!(r.w.status.contains("blocks.json"), "{}", r.w.status);
    assert_eq!(r.blocks.generation, 0);
    let _ = std::fs::remove_dir_all(&r.store.0);
}

fn source(hash: &str) -> Vec<PackSource> {
    vec![PackSource { id: "cave-stone".into(), version: "1.0.0".into(), blake3: hash.into() }]
}

fn through(r: &mut Rig, packs: Vec<PackSource>) {
    let motion = vox_core::travel::Motion { velocity: [0.0; 3], yaw: 0.0 };
    let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
    let _ = r.w.travelled(&pal, &crate::LocalAvatar::default(), "ws://b.test/w/2/ws", None, [1.0, 2.0, 3.0], motion, vox_core::travel::Frame::SAME, packs);
}

#[test]
fn a_portal_to_a_world_whose_pack_cannot_be_had_stays_in_the_old_world() {
    let (hash, _) = cave_stone();
    let mut r = rig("travel-no", std::collections::HashMap::new());
    through(&mut r, source(&hash));
    assert!(r.w.travel_pending(), "the hop waits for the packs");
    assert_eq!(r.w.url.as_deref(), Some("ws://a.test/w/1/ws"));
    r.run();
    assert!(!r.w.travel_pending());
    assert_eq!(r.w.url.as_deref(), Some("ws://a.test/w/1/ws"), "still in the old world");
    assert!(!r.w.travelling());
    assert!(r.w.notice.as_ref().is_some_and(|(n, _)| n.contains("cave-stone")));
}

#[test]
fn a_portal_goes_through_once_its_packs_are_here() {
    let (hash, served) = cave_stone();
    let mut r = rig("travel-yes", served);
    through(&mut r, source(&hash));
    r.run();
    assert_eq!(r.w.url.as_deref(), Some("ws://b.test/w/2/ws"));
    assert!(r.w.travelling());
    let _ = std::fs::remove_dir_all(&r.store.0);
}

#[test]
fn a_list_that_is_not_sane_is_refused_without_a_fetch() {
    let (hash, _) = cave_stone();
    let mut r = rig("travel-twice", std::collections::HashMap::new());
    let mut twice = source(&hash);
    twice.push(twice[0].clone());
    through(&mut r, twice);
    assert!(!r.w.travel_pending());
    assert_eq!(r.w.url.as_deref(), Some("ws://a.test/w/1/ws"));
}

/// A held crossing keeps `ready` while the new link connects: until its Hello is sent, only Hello
/// and Watch may go out on it (the server answers anything else with a Bye). The Poses and Views
/// the frame's systems queue would otherwise go out first.
#[test]
fn nothing_but_hello_goes_out_on_a_new_link_until_it_is_greeted() {
    use vox_core::wire::ToServer;
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/w/1/ws".into()), "me".into());
    w.ready = true;
    let pose = ToServer::Pose { at: [0.0; 3], blob: Vec::new() };
    let view = ToServer::View(vox_core::wire::View { centre: ChunkKey([0; 3]), radius: 4, rings: 0, budget_kbps: 0 });
    let hello = ToServer::Hello { protocol: vox_core::wire::PROTOCOL, name: "me".into(), avatar: Vec::new(), token: None, resume: None };
    assert!(!w.session.greeted() && !w.may_send(&pose) && !w.may_send(&view) && !w.may_send(&ToServer::Respawn));
    assert!(w.may_send(&hello) && w.may_send(&ToServer::Watch { protocol: vox_core::wire::PROTOCOL }));
    w.session.greet();
    assert!(w.may_send(&pose) && w.may_send(&view));
    // a new link (a connect, or a trip through a portal) starts without Hello again
    w.connect();
    assert!(!w.session.greeted() && !w.may_send(&pose));
    w.session.greet();
    w.travel("ws://b.test/w/2/ws", Arrival { pos: [0.0; 3], yaw: 0.0, cam_yaw: 0.0, zoom: 1.0, move_yaw: None, vy: 0.0 });
    assert!(!w.session.greeted() && !w.may_send(&pose), "a trip through a portal waits for the new world's hello");
}

#[test]
fn only_hello_and_watch_are_allowed_before_hello() {
    use vox_core::wire::ToServer;
    let view = ToServer::View(vox_core::wire::View { centre: ChunkKey([0; 3]), radius: 4, rings: 0, budget_kbps: 0 });
    assert!(super::super::allowed_before_hello(&ToServer::Hello { protocol: 1, name: "a".into(), avatar: Vec::new(), token: None, resume: None }));
    assert!(super::super::allowed_before_hello(&ToServer::Watch { protocol: 1 }));
    // a Pose, and the second View the server would answer with a Bye, are held back
    assert!(!super::super::allowed_before_hello(&ToServer::Pose { at: [0.0; 3], blob: Vec::new() }));
    assert!(!super::super::allowed_before_hello(&view));
}

fn base_palette() -> crate::blocks::Palette {
    crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
}

/// Two packs that name one hash: the list is sane (ids and offsets differ), the loader refuses it.
fn same_hash_twice(hash: &str) -> Vec<PackRef> {
    let mut two = refs(hash);
    two.push(PackRef { id: "other-stone".into(), offset: 2303, ..two[0].clone() });
    two
}

#[test]
fn a_reconnect_says_hello_while_the_packs_load() {
    let (hash, _) = cave_stone();
    let mut r = rig("reconnect", std::collections::HashMap::new());
    join(&mut r, &hash);
    assert!(r.w.packs_wait());
    // the link's data waits for the packs; its statuses do not
    assert!(r.w.holds(&Incoming::Data(vec![1])));
    assert!(!r.w.holds(&Incoming::Status("Reconnecting".into())) && !r.w.holds(&Incoming::Status("Connected".into())));
    r.w.hold(std::iter::once(Incoming::Data(vec![1, 2, 3])));
    let av = crate::LocalAvatar::default();
    on_status(&mut r.w, &av, "Reconnecting".into());
    assert!(r.w.deferred.is_empty() && !r.w.session.greeted(), "the data held was the dead socket's");
    assert!(r.w.packs_wait(), "the load goes on");
    assert!(r.w.sent.lock().unwrap_or_else(|e| e.into_inner()).is_empty(), "nothing goes out on a dead socket");
    on_status(&mut r.w, &av, "Connected".into());
    assert!(r.w.session.greeted() && r.w.packs_wait(), "the hello goes out while the packs load");
    let sent = r.w.sent.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(sent.iter().any(|b| matches!(wire::decode::<ToServer>(b), Ok(ToServer::Hello { .. }))), "no hello among {} sends", sent.len());
}

#[test]
fn a_final_bye_held_behind_the_packs_is_not_overtaken_by_the_close() {
    let (hash, _) = cave_stone();
    let mut r = rig("final-bye", std::collections::HashMap::new());
    join(&mut r, &hash);
    assert!(r.w.packs_wait());
    // the Bye is data and waits; the close after it waits too, so it cannot schedule a redial first
    assert!(r.w.holds(&Incoming::Status("Closed".into())));
    r.w.hold(std::iter::once(Incoming::Data(vec![9])));
    // replayed in order, the Bye comes first: a final reason, no redial, and the dead socket's
    // held data and load are let go
    r.w.on_bye("you joined again from another place".into());
    assert_eq!(r.w.status, "you joined again from another place");
    assert!(r.w.session.redial_at().is_none() && r.w.deferred.is_empty() && !r.w.packs_wait());
    r.w.link_closed();
    assert!(r.w.session.redial_at().is_none(), "the close after a final Bye changes nothing");
}

#[test]
fn a_refusal_at_packs_ends_the_batch() {
    let (hash, _) = cave_stone();
    let pal = base_palette();
    // the same pack and range twice, and the same hash twice: both are refused on the spot
    let mut r = rig("batch", std::collections::HashMap::new());
    let mut twice = refs(&hash);
    twice.push(twice[0].clone());
    assert!(r.w.packs_arrived(twice, &pal), "an insane list ends the batch");
    assert!(r.w.link.is_none() && !r.w.ready && r.w.deferred.is_empty());
    assert!(r.w.status.contains("can't read"), "{}", r.w.status);
    let mut r = rig("batch-hash", std::collections::HashMap::new());
    assert!(r.w.packs_arrived(same_hash_twice(&hash), &pal), "a list the loader will not take ends the batch");
    assert!(r.w.pack_job.is_none() && !r.w.packs_wait(), "nothing is waiting, so a Ready after it would be taken in: `receive` must stop");
    assert!(r.w.notice.is_some());
    // a good list starts a load and the batch is held, not dropped
    let mut r = rig("batch-ok", std::collections::HashMap::new());
    assert!(!r.w.packs_arrived(refs(&hash), &pal));
    assert!(r.w.packs_wait());
}

#[test]
fn a_world_whose_packs_fail_after_a_portal_turns_the_trip_back() {
    let (hash, _) = cave_stone();
    let mut r = rig("join-back", std::collections::HashMap::new());
    // the Welcome moved `travel` to `back`
    r.w.back = Some(("ws://a.test/w/1/ws".into(), 0.0, [1.0, 2.0, 3.0]));
    r.w.url = Some("ws://b.test/w/2/ws".into());
    join(&mut r, &hash);
    r.run();
    assert!(r.w.travelling() && r.w.status.starts_with("Can't reach the world"), "{}", r.w.status);
    assert!(r.w.link.is_none() && !r.w.ready);
    r.w.travel_check();
    assert_eq!(r.w.url.as_deref(), Some("ws://a.test/w/1/ws"), "back where you came from");
    assert!(!r.w.travelling());
}

#[test]
fn a_world_joined_directly_that_fails_stays_with_its_message() {
    let (hash, _) = cave_stone();
    let mut r = rig("join-stay", std::collections::HashMap::new());
    join(&mut r, &hash);
    r.run();
    assert!(!r.w.travelling() && r.w.status.contains("cave-stone"), "{}", r.w.status);
}

#[test]
fn what_a_load_holds_back_has_a_limit() {
    let mut r = rig("held", std::collections::HashMap::new());
    let chunk = || Incoming::Data(vec![0; 1024 * 1024]);
    r.w.hold((0..60).map(|_| chunk()));
    assert_eq!(r.w.deferred.len(), 60, "under the limit it is kept");
    r.w.hold((0..10).map(|_| chunk()));
    assert!(r.w.deferred.is_empty() && r.w.status.contains("too much"), "{}", r.w.status);
}

#[test]
fn a_game_whose_base_blocks_differ_from_the_worlds_refuses_it() {
    let (hash, served) = cave_stone();
    let mut r = rig("skew", served);
    // the Welcome's names (the server's base list) are not this game's
    r.w.names = vec!["not-a-block".into()];
    join(&mut r, &hash);
    r.run();
    assert!(r.w.status.contains("not the ones this world was built with"), "{}", r.w.status);
    let _ = std::fs::remove_dir_all(&r.store.0);
}
