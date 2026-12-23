use std::net::TcpListener;
use std::time::Duration;

use bevy::asset::AssetPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use vox_core::travel::{DoorState, Frame, Motion};
use vox_core::wire::{self, ToClient, VoicePacket};
use vox_core::world::{Bounds, Chunk, ChunkKey, Why};

use super::{Class, Intake, OVERTAKE_BYTES, OVERTAKE_MOST, class, class_of, tag};
use crate::client::{Incoming, WorldClient, open_link, receive};

fn data(m: &ToClient) -> Incoming {
    Incoming::Data(wire::encode(m))
}

fn chunk(i: i32) -> ToClient {
    let mut world = vox_core::World::new(Bounds::default(), 4);
    world.set([0, 0, 0], 1);
    let c: &Chunk = world.chunk(ChunkKey([0; 3])).expect("a chunk with a block in it");
    ToClient::Chunk { key: ChunkKey([i, 0, 0]), version: 1, data: c.encode() }
}

fn notice(text: &str) -> ToClient {
    ToClient::Notice { text: text.into() }
}

fn dialogue() -> ToClient {
    ToClient::Dialogue { agent: 7, line: "Hello there".into(), choices: vec!["Bye".into()] }
}

/// A client in a world whose link is open and silent (the other end takes the TCP connection and
/// never answers), with a share of nothing: each frame takes one message in order.
struct Rig {
    app: App,
    _far_end: TcpListener,
}

impl Rig {
    fn new(queued: &[ToClient]) -> Rig {
        let far_end = TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!("ws://{}/ws", far_end.local_addr().expect("its address"));
        let mut w = WorldClient::new(Some(url.clone()), "me".into());
        w.link = Some(open_link(url));
        w.deferred = queued.iter().map(data).collect();

        let palette = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
        let blocks = crate::blocks::Blocks {
            palette: Some(palette),
            rects: Default::default(),
            materials: crate::blocks::read_index(&crate::files::base()),
            arrays: Default::default(),
            tables: None,
            solid: default(),
            glass: default(),
            world_solid: default(),
            water: default(),
            flame: default(),
            status: String::new(),
            sources: crate::blocks::TileSources::base_only(),
            generation: 0,
        };
        let mut detail = crate::detail::Detail::of(None);
        detail.mesh_budget_ms = 0;

        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.insert_resource(w)
            .insert_resource(blocks)
            .insert_resource(detail)
            .init_resource::<crate::LocalAvatar>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<crate::blocks::BlockMaterial>>()
            .init_resource::<Assets<crate::blocks::WaterMaterial>>()
            .init_resource::<crate::entities::WorldEntities>()
            .init_resource::<crate::fire_draw::FireDirty>()
            .init_resource::<crate::agents::AgentViews>();
        Rig { app, _far_end: far_end }
    }

    fn frame(&mut self) {
        self.app.world_mut().run_system_once(receive).expect("receive runs");
    }

    fn w(&self) -> &WorldClient {
        self.app.world().resource::<WorldClient>()
    }

    fn views(&self) -> &crate::agents::AgentViews {
        self.app.world().resource::<crate::agents::AgentViews>()
    }
}

#[test]
fn a_dialogue_behind_chunks_is_handled_in_the_same_frame() {
    const N: i32 = 20;
    let mut queued: Vec<ToClient> = (0..N).map(chunk).collect();
    queued.push(dialogue());
    let mut r = Rig::new(&queued);
    r.frame();
    assert_eq!(r.w().stats.chunks_in, 1, "the share of chunks is as before");
    assert_eq!(r.views().dialogue.as_ref().map(|d| d.line.as_str()), Some("Hello there"));
    assert_eq!(r.w().deferred.len(), N as usize - 1, "the other chunks still wait");
    // and they are taken in the order sent, one a frame
    for i in 1..N {
        assert!(r.w().view.confirmed.chunk(ChunkKey([i, 0, 0])).is_none());
        r.frame();
        assert!(r.w().view.confirmed.chunk(ChunkKey([i, 0, 0])).is_some(), "chunk {i}");
    }
    assert!(r.w().deferred.is_empty());
}

#[test]
fn nothing_goes_ahead_of_a_message_that_moves_you() {
    let at = [3.0, 9.0, 3.0];
    let mut r = Rig::new(&[chunk(0), chunk(1), ToClient::Correct { at }, notice("after")]);
    r.frame();
    r.frame();
    assert_eq!(r.w().stats.chunks_in, 2);
    assert!(r.w().notice.is_none(), "the notice waits behind the Correct");
    assert_eq!(r.w().deferred.len(), 2);
    r.frame();
    assert_eq!(r.w().body.pos, at);
    assert_eq!(r.w().notice.as_ref().map(|n| n.0.as_str()), Some("after"));
    assert!(r.w().deferred.is_empty());
}

/// A world's law refuses an edit with a general reason, then says its own: the player is left with
/// the law's.
#[test]
fn a_laws_notice_is_not_replaced_by_the_refusal_sent_before_it() {
    let mut r = Rig::new(&[chunk(0), chunk(1), ToClient::Refused { id: 1, why: Why::Outside }, notice("No digging in the garden")]);
    for _ in 0..4 {
        r.frame();
    }
    assert!(r.w().deferred.is_empty());
    assert_eq!(r.w().notice.as_ref().map(|n| n.0.as_str()), Some("No digging in the garden"));
}

/// Which of `msgs` wait, in a frame with a share of nothing.
fn waiting(msgs: &[Incoming]) -> Vec<bool> {
    let mut intake = Intake::new(Duration::ZERO);
    msgs.iter().map(|m| intake.waits(m)).collect()
}

#[test]
fn only_overtaking_messages_go_ahead_and_none_past_a_barrier() {
    let msgs = [chunk(0), chunk(1), dialogue(), ToClient::Ready, notice("a"), ToClient::Bye { why: "full".into() }, notice("b")];
    let msgs: Vec<Incoming> = msgs.iter().map(data).collect();
    assert_eq!(waiting(&msgs), [false, true, false, true, false, true, true]);
    let msgs = [data(&chunk(0)), data(&chunk(1)), Incoming::Status("Closed".into()), data(&notice("a"))];
    assert_eq!(waiting(&msgs), [false, true, true, true]);
    // the other statuses are taken at once
    let msgs = [data(&chunk(0)), data(&chunk(1)), Incoming::Status("Reconnecting".into())];
    assert_eq!(waiting(&msgs), [false, true, false]);
}

#[test]
fn a_frame_takes_only_so_many_ahead_and_keeps_their_order() {
    let mut msgs = vec![data(&chunk(0)), data(&chunk(1))];
    msgs.extend((0..OVERTAKE_MOST + 3).map(|_| data(&notice("n"))));
    let waits = waiting(&msgs);
    assert_eq!(waits.iter().filter(|w| !**w).count(), 1 + OVERTAKE_MOST);
    assert!(waits[2..2 + OVERTAKE_MOST].iter().all(|w| !w));
    assert!(waits[2 + OVERTAKE_MOST..].iter().all(|w| *w));
    // by bytes: the one that crosses the cap goes, what follows waits, small as it is
    let big = "x".repeat(OVERTAKE_BYTES / 2 + 1);
    let msgs: Vec<Incoming> = [chunk(0), chunk(1), notice(&big), notice(&big), notice("small")].iter().map(data).collect();
    assert_eq!(waiting(&msgs), [false, true, false, false, true]);
}

/// One of every variant.
fn every() -> Vec<ToClient> {
    use ToClient as M;
    let s = String::new;
    let key = ChunkKey([0; 3]);
    let id = vox_core::entity::EntityId(1);
    let weather = vox_core::weather::Weather::with_grid(Default::default(), 1, [2, 2, 2], [8.0, 5.0, 8.0], [0.0, 0.0]).keyframe();
    vec![
        M::Welcome { you: 0, world: s(), palette: Vec::new(), block_size: 0.25, bounds: Bounds::default(), spawn: [0.0; 3], settings: s(), name: s(), signed_packs: Vec::new() },
        chunk(0),
        M::Ready,
        M::Edits(Vec::new()),
        M::Refused { id: 1, why: Why::Outside },
        M::Joined { player: 1, name: s(), avatar: Vec::new() },
        M::Left { player: 1 },
        M::Pose { player: 1, blob: Vec::new() },
        M::Weather(Box::new(weather)),
        M::Bye { why: s() },
        M::Correct { at: [0.0; 3] },
        M::Travel { url: s(), ticket: None, arrive: [0.0; 3], motion: Motion::default(), frame: Frame::SAME, packs: Vec::new() },
        M::Notice { text: s() },
        M::Voice { player: 1, packet: VoicePacket { channel: 0, seq: 0, samples: 0, pred: 0, index: 0, data: Vec::new() } },
        M::Entities(Vec::new()),
        M::EntityRefused { id: 1, why: vox_core::entity::EntityWhy::NotYours },
        M::EntityDone { id: 1, entity: id, seq: 1 },
        M::Prepare { url: s(), ticket: None, frame: Frame::SAME, packs: Vec::new() },
        M::DoorState { portal: s(), state: DoorState::Unknown },
        M::FarTile { key: [0; 3], depth: 0, bytes: Vec::new() },
        M::ChunkState { key, data: Vec::new() },
        M::State(Vec::new()),
        M::FillDone { id: 1, seq: 1, changed: 0, left: 0 },
        M::Rights { editor: false, plots: Vec::new() },
        M::Packs { required: Vec::new() },
        M::ScriptDone { id: 1, hash: [0; 16] },
        M::Ghost { player: 1 },
        M::Health { hp: 1, max: 2 },
        M::CopyDone { id: 1, size: [1; 3], solid: 0 },
        M::Elsewhere { player: 1, offset: [0; 3] },
        M::Agents(Vec::new()),
        M::ChunkLight { key, data: Vec::new() },
        M::Light(Vec::new()),
        M::Waypoints(Vec::new()),
        M::Arrived { at: [0.0; 3], yaw: 0.0 },
        M::AgentActs(Vec::new()),
        M::Talkable(Vec::new()),
        M::Dialogue { agent: 1, line: s(), choices: Vec::new() },
        M::DialogueEnd { agent: 1 },
        M::FarWaypoints(Vec::new()),
        M::Resume { token: s() },
        M::TemplateSaved { id: 1 },
        M::Companions(Vec::new()),
        M::Combat(Vec::new()),
        M::Shots(Vec::new()),
        M::Inventory { coins: 0, bag: Vec::new(), equipped: Vec::new() },
        M::Drops(Vec::new()),
        M::Quests(Vec::new()),
        M::Moved { seq: 0, at: [0.0; 3], vy: 0.0, move_v: [0.0; 2], grounded: false },
    ]
}

#[test]
fn the_class_read_off_the_wire_is_the_messages_own() {
    let all = every();
    // one of each: the tags run from 0 to the last with none missing
    let mut tags: Vec<u32> = all.iter().filter_map(|m| tag(&wire::encode(m))).collect();
    tags.sort_unstable();
    assert_eq!(tags, (0..all.len() as u32).collect::<Vec<_>>());
    // and the wire has no variant after them: one appended must be added to `every` and `TAGS`
    let mut past = postcard::to_stdvec(&(all.len() as u32)).expect("a tag");
    past.extend([0; 64]);
    assert!(wire::decode::<ToClient>(&past).is_err(), "a variant is missing from `every`");
    for m in &all {
        assert_eq!(class_of(&wire::encode(m)), class(m), "{m:?}");
    }
    // a variant this build does not know keeps everything behind it
    assert_eq!(class_of(&postcard::to_stdvec(&(all.len() as u32)).expect("a tag")), Class::Barrier);
}
