use super::*;
use crate::edit::FillMode;
use crate::entity::{Axis, Dest, Portal, Spawn};

fn pack(id: &str, k: u16) -> PackRef {
    PackRef { id: id.into(), version: "1.0.0".into(), blake3: "ab".repeat(32), offset: crate::pack::offset(k as usize) as u16, count: 5 }
}

fn source(id: &str) -> PackSource {
    PackSource { id: id.into(), version: "1.0.0".into(), blake3: format!("{:0>64}", id.len() * 7 + id.bytes().map(|b| b as usize).sum::<usize>()) }
}

fn spawn() -> Component {
    Component::Spawn(Spawn { at: [1.0, 2.0, 3.0], yaw: 90.0 })
}

#[test]
fn round_trips() {
    let msgs = vec![
        ToClient::Welcome {
            you: 3,
            world: "yard".into(),
            palette: vec!["grass".into(), "stone".into()],
            block_size: crate::BLOCK_M,
            bounds: Bounds::default(),
            spawn: [0.5, 0.0, 0.5],
            settings: r#"{"sky":"void"}"#.into(),
            name: "Sam".into(),
            signed_packs: vec![
                PackUse { name: "vox".into(), publisher: "ab".repeat(32), version: 3, id: "cd".repeat(32), urls: vec!["https://vox.fail/packs".into()] },
                PackUse { name: "acme-castle".into(), publisher: "01".repeat(32), version: 1, id: "23".repeat(32), urls: vec![] },
            ],
        },
        ToClient::Chunk { key: ChunkKey([-1, 0, 2]), version: 9, data: vec![1, 2, 3] },
        ToClient::Ready,
        ToClient::Edits(vec![Applied { seq: 1 << 40, player: 2, id: 7, cell: [-5, 3, 100], block: 0 }]),
        ToClient::Refused { id: 4, why: Why::TooFar },
        ToClient::Joined { player: 1, name: "Ann".into(), avatar: vec![9] },
        ToClient::Left { player: 1 },
        ToClient::Pose { player: 1, blob: vec![0; 40] },
        ToClient::Bye { why: "full".into() },
        ToClient::Correct { at: [1.0, 2.0, 3.0] },
        ToClient::Travel {
            url: ":7781".into(),
            ticket: Some("t1.a.b".into()),
            arrive: [0.0, 0.0, 11.5],
            motion: Motion { velocity: [0.0, -40.0, 1.0], yaw: 1.5 },
            frame: Frame { offset: [4096.0, -8000.0, 0.0], turn: 0.5 },
            packs: vec![source("cave-stone")],
        },
        ToClient::Notice { text: "The altar: reached".into() },
        ToClient::Entities(vec![
            EntityChange { seq: 1 << 40, entity: EntityId(3), component: Some(spawn()) },
            EntityChange { seq: (1 << 40) | 1, entity: EntityId(4), component: None },
        ]),
        ToClient::EntityRefused { id: 5, why: EntityWhy::Changed },
        ToClient::EntityDone { id: 6, entity: EntityId(3), seq: (1 << 40) | 2 },
        ToClient::ScriptDone { id: 9, hash: [7; 16] },
        ToClient::Ghost { player: 4 },
        ToClient::Health { hp: 7, max: 20 },
        ToClient::CopyDone { id: 14, size: [2, 3, 4], solid: 17 },
        ToClient::Elsewhere { player: 4, offset: [-1024, 0, 2048] },
        ToClient::Prepare { url: "/w/sea/ws".into(), ticket: None, frame: Frame::moved([0.0, -8000.0, 0.0]), packs: vec![] },
        ToClient::Prepare { url: "/w/sea/ws".into(), ticket: None, frame: Frame::SAME, packs: vec![source("lunar-dust")] },
        ToClient::DoorState { portal: "Down Gate".into(), state: DoorState::Restricted(crate::travel::Restriction::Party) },
        ToClient::FarTile { key: [-1, 0, 3], depth: 6, bytes: vec![0xff, 3, 0, 1] },
        ToClient::ChunkState { key: ChunkKey([0, -2, 5]), data: vec![1, 2, 3] },
        ToClient::State(vec![
            StateChange { cell: [1, -2, 3], kind: 1, value: 40_000 },
            StateChange { cell: [1, -2, 3], kind: 9, value: 0 },
        ]),
        ToClient::FillDone { id: 8, seq: (1 << 40) | 3, changed: 4096, left: 12 },
        ToClient::Rights {
            editor: false,
            plots: vec![PlotRect { x0: -16, z0: 0, x1: 16, z1: 32, mine: true }, PlotRect { x0: 16, z0: 0, x1: 48, z1: 32, mine: false }],
        },
        ToClient::Packs { required: vec![] },
        ToClient::Packs { required: vec![pack("cave-stone", 0), pack("lunar-dust", 1)] },
        ToClient::Agents(vec![
            AgentChange::Appear { id: 7, look: crate::agent::Look::Character { model: "villager".into() }, name: "Mabel".into(), at: [16, -32, 8], yaw: 64 },
            AgentChange::Move { id: 7, at: [20, -32, 9], yaw: 65, anim: Anim::Walk, tick: 1234 },
            AgentChange::Gone { id: 7 },
        ]),
        ToClient::ChunkLight { key: ChunkKey([-1, 0, 2]), data: vec![0x0f, 0x10, 0xff, 0x00] },
        ToClient::Light(vec![LightChange { cell: [-5, 3, 100], sky: 15, block: 0 }, LightChange { cell: [0, 0, 0], sky: 0, block: 7 }]),
    ];
    for m in msgs {
        let back: ToClient = decode(&encode(&m)).unwrap();
        assert_eq!(back, m);
    }
    let m = ToServer::Hello { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![1], token: Some("w1.a.b".into()), resume: Some("r1.a".into()) };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    let m = ToServer::Promote { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![1], token: Some("t1.a.b".into()) };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    assert_eq!(encode(&m)[0], 26);
    let m = ToClient::Resume { token: "r1.a".into() };
    assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
    let m = ToServer::Through { portal: "yard".into(), side: -1, motion: Motion { velocity: [1.0, -2.0, 3.0], yaw: 0.25 } };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    let m = ToServer::Edit { id: 1, cell: [1, -2, 3], block: 5 };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    // an edit is small
    assert!(encode(&m).len() < 12);

    let msgs = vec![
        ToServer::Put { id: 1, entity: None, expect: None, component: spawn() },
        ToServer::Put { id: 2, entity: Some(EntityId(3)), expect: Some(1 << 40), component: spawn() },
        ToServer::Remove { id: 3, entity: EntityId(3), expect: None },
        ToServer::Build { id: 4, node: EntityId(9) },
        ToServer::Unbuild { id: 5, build: 4 },
        ToServer::View(View { centre: ChunkKey([-3, 0, 12]), radius: 16, rings: 3, budget_kbps: 4000 }),
        ToServer::Fill { id: 9, min: [-3, 0, 5], max: [2, 9, 40], block: 4, mode: FillMode::Solid },
        ToServer::Fill { id: 10, min: [2, 9, 40], max: [-3, 0, 5], block: 0, mode: FillMode::Hollow },
        ToServer::Fill { id: 11, min: [0, 0, 0], max: [7, 3, 7], block: 4, mode: FillMode::Walls },
        ToServer::Fill { id: 12, min: [0, 0, 0], max: [7, 3, 7], block: 4, mode: FillMode::Replace { from: 2 } },
        ToServer::Respawn,
        ToServer::Use { prop: EntityId(12) },
        ToServer::UseBlock { id: 65535, cell: [-3, 0, 12] },
        ToServer::UseBlock { id: 1, cell: [0, 0, 0] },
        ToServer::PutScript { id: 13, source: "print('hi')\n".into() },
        ToServer::Copy { id: 14, min: [-3, 0, 12], max: [4, 9, 40] },
        ToServer::Paste { id: 15, at: [-3, 0, 12], turn: 3, mirror: true, air: false },
    ];
    for m in msgs {
        assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    }
}

#[test]
fn a_full_batch_of_typical_portals_fits_one_message() {
    let portal = Component::Portal(Portal {
        name: "yard gate".into(),
        at: [0.0, 0.0, 11.5],
        axis: Axis::Z,
        size: [8.0, 16.0],
        yaw: 180.0,
        level: "void".into(),
        to: Dest::Url { url: ":7781".into(), arrive: [0.0, 0.0, -39.5] },
        key: Some(-1_234_567_890),
    });
    let batch: Vec<EntityChange> = (0..ENTITIES_PER_MESSAGE as u32)
        .map(|i| EntityChange { seq: (1 << 40) | i as u64, entity: EntityId(i), component: Some(portal.clone()) })
        .collect();
    let bytes = encode(&ToClient::Entities(batch.clone()));
    assert!(bytes.len() < MAX_MESSAGE, "a batch is {} bytes", bytes.len());
    assert_eq!(decode::<ToClient>(&bytes).unwrap(), ToClient::Entities(batch));
}

fn voice() -> VoicePacket {
    VoicePacket {
        channel: VOICE_PARTY,
        seq: 42,
        samples: VOICE_SAMPLES,
        pred: -300,
        index: 88,
        data: vec![0x5a; VOICE_BYTES],
    }
}

#[test]
fn voice_round_trips_and_is_small() {
    let m = ToServer::Voice(voice());
    let bytes = encode(&m);
    assert_eq!(decode::<ToServer>(&bytes).unwrap(), m);
    assert!(bytes.len() < 200, "voice packet is {} bytes", bytes.len());

    let m = ToClient::Voice { player: 9, packet: voice() };
    let bytes = encode(&m);
    assert_eq!(decode::<ToClient>(&bytes).unwrap(), m);
    assert!(bytes.len() < 200, "voice packet is {} bytes", bytes.len());
    assert!(m.droppable());
}

#[test]
fn voice_valid_rejects_bad_packets() {
    assert!(voice().valid());
    let mut p = voice();
    p.channel = 2;
    assert!(!p.valid());
    let mut p = voice();
    p.samples = VOICE_SAMPLES - 1;
    assert!(!p.valid());
    let mut p = voice();
    p.data.pop();
    assert!(!p.valid());
    let mut p = voice();
    p.index = 89;
    assert!(!p.valid());
}

#[test]
fn old_variants_keep_their_first_byte() {
    // the variant index is the first byte postcard writes; old players rely on it
    assert_eq!(encode(&ToServer::Hello { protocol: PROTOCOL, name: String::new(), avatar: vec![], token: None, resume: None })[0], 0);
    assert_eq!(encode(&ToServer::Edit { id: 0, cell: [0, 0, 0], block: 0 })[0], 1);
    assert_eq!(encode(&ToServer::Watch { protocol: PROTOCOL })[0], 4);
    assert_eq!(encode(&ToServer::Through { portal: String::new(), side: 1, motion: Motion::default() })[0], 5);
    assert_eq!(encode(&ToServer::Voice(voice()))[0], 6);
    assert_eq!(encode(&ToClient::Ready)[0], 2);
    assert_eq!(encode(&ToClient::Correct { at: [0.0; 3] })[0], 10);
    assert_eq!(encode(&ToClient::Travel { url: String::new(), ticket: None, arrive: [0.0; 3], motion: Motion::default(), frame: Frame::SAME, packs: vec![] })[0], 11);
    assert_eq!(encode(&ToClient::Notice { text: String::new() })[0], 12);
    assert_eq!(encode(&ToClient::Voice { player: 0, packet: voice() })[0], 13);
    assert_eq!(encode(&ToServer::Put { id: 0, entity: None, expect: None, component: spawn() })[0], 7);
    assert_eq!(encode(&ToServer::Remove { id: 0, entity: EntityId(0), expect: None })[0], 8);
    assert_eq!(encode(&ToServer::Build { id: 0, node: EntityId(0) })[0], 9);
    assert_eq!(encode(&ToServer::Unbuild { id: 0, build: 0 })[0], 10);
    assert_eq!(encode(&ToClient::Entities(vec![]))[0], 14);
    assert_eq!(encode(&ToClient::EntityRefused { id: 0, why: EntityWhy::Invalid })[0], 15);
    assert_eq!(encode(&ToClient::EntityDone { id: 0, entity: EntityId(0), seq: 0 })[0], 16);
    assert_eq!(encode(&ToClient::Prepare { url: String::new(), ticket: None, frame: Frame::SAME, packs: vec![] })[0], 17);
    assert_eq!(encode(&ToClient::DoorState { portal: String::new(), state: DoorState::Unknown })[0], 18);
    assert_eq!(encode(&ToClient::FarTile { key: [0; 3], depth: 0, bytes: vec![] })[0], 19);
    assert_eq!(encode(&ToServer::View(View { centre: ChunkKey([0; 3]), radius: 0, rings: 0, budget_kbps: 0 }))[0], 11);
    assert_eq!(encode(&ToClient::ChunkState { key: ChunkKey([0; 3]), data: vec![] })[0], 20);
    assert_eq!(encode(&ToClient::State(vec![]))[0], 21);
    assert_eq!(encode(&ToServer::Fill { id: 0, min: [0; 3], max: [0; 3], block: 0, mode: FillMode::Solid })[0], 12);
    assert_eq!(encode(&ToClient::FillDone { id: 0, seq: 0, changed: 0, left: 0 })[0], 22);
    assert_eq!(encode(&ToClient::Rights { editor: false, plots: vec![] })[0], 23);
    assert_eq!(encode(&ToServer::Respawn)[0], 13);
    assert_eq!(encode(&ToServer::Use { prop: EntityId(0) })[0], 14);
    assert_eq!(encode(&ToClient::Packs { required: vec![] })[0], 24);
    assert_eq!(encode(&ToServer::UseBlock { id: 0, cell: [0; 3] })[0], 15);
    assert_eq!(encode(&ToServer::PutScript { id: 0, source: String::new() })[0], 16);
    assert_eq!(encode(&ToClient::ScriptDone { id: 0, hash: [0; 16] })[0], 25);
    assert_eq!(encode(&ToClient::Ghost { player: 0 })[0], 26);
    assert_eq!(encode(&ToClient::Health { hp: 0, max: 0 })[0], 27);
    assert_eq!(encode(&ToServer::Copy { id: 0, min: [0; 3], max: [0; 3] })[0], 17);
    assert_eq!(encode(&ToServer::Paste { id: 0, at: [0; 3], turn: 0, mirror: false, air: false })[0], 18);
    assert_eq!(encode(&ToClient::CopyDone { id: 0, size: [0; 3], solid: 0 })[0], 28);
    assert_eq!(encode(&ToClient::Elsewhere { player: 0, offset: [0; 3] })[0], 29);
    assert_eq!(encode(&ToClient::Agents(vec![]))[0], 30);
    // light came after the agents on main, so it takes 31 and 32, not the 30 and 31 it had on
    // its own branch. Nothing before it moves.
    assert_eq!(encode(&ToClient::ChunkLight { key: ChunkKey([0; 3]), data: vec![] })[0], 31);
    assert_eq!(encode(&ToClient::Light(vec![]))[0], 32);
    assert_eq!(encode(&ToClient::Waypoints(vec![]))[0], 33);
    assert_eq!(encode(&ToClient::AgentActs(vec![]))[0], 35);
}

#[test]
fn the_older_server_messages_keep_their_first_byte() {
    // the variants that the pins above do not reach: with the protocol 18 bump, nothing
    // before ChunkLight may move, so each of these is checked here too
    let welcome = ToClient::Welcome {
        you: 0,
        world: String::new(),
        palette: vec![],
        block_size: 0.0,
        bounds: Bounds::default(),
        spawn: [0.0; 3],
        settings: String::new(),
        name: String::new(),
        signed_packs: vec![],
    };
    assert_eq!(encode(&welcome)[0], 0);
    assert_eq!(encode(&ToClient::Chunk { key: ChunkKey([0; 3]), version: 0, data: vec![] })[0], 1);
    assert_eq!(encode(&ToClient::Edits(vec![]))[0], 3);
    assert_eq!(encode(&ToClient::Refused { id: 0, why: Why::TooFar })[0], 4);
    assert_eq!(encode(&ToClient::Joined { player: 0, name: String::new(), avatar: vec![] })[0], 5);
    assert_eq!(encode(&ToClient::Left { player: 0 })[0], 6);
    assert_eq!(encode(&ToClient::Pose { player: 0, blob: vec![] })[0], 7);
    assert_eq!(encode(&ToClient::Bye { why: String::new() })[0], 9);
}

#[test]
fn pack_refs_from_the_network_are_held_to_limits() {
    assert!(pack("cave-stone", 0).valid());
    assert!(pack("abc", 63).valid(), "the last range");
    let good = pack("cave-stone", 0);
    let bad = |f: &dyn Fn(&mut PackRef)| {
        let mut p = good.clone();
        f(&mut p);
        assert!(!p.valid(), "{p:?}");
    };
    bad(&|p| p.id = "ab".into());
    bad(&|p| p.id = "a".repeat(33));
    bad(&|p| p.id = "-cave".into());
    bad(&|p| p.id = "cave-".into());
    bad(&|p| p.id = "Cave".into());
    bad(&|p| p.id = "../cave".into());
    bad(&|p| p.version = String::new());
    bad(&|p| p.version = "1".repeat(33));
    bad(&|p| p.version = "1/2".into());
    bad(&|p| p.blake3 = "ab".repeat(31));
    bad(&|p| p.blake3 = "AB".repeat(32));
    bad(&|p| p.blake3 = "zz".repeat(32));
    bad(&|p| p.offset = 0);
    bad(&|p| p.offset = PACK_BASE_IDS as u16 - 1);
    bad(&|p| p.offset = PACK_BASE_IDS as u16 + 1);
    bad(&|p| p.offset = crate::pack::offset(64) as u16);
    bad(&|p| p.offset = u16::MAX);
    bad(&|p| p.count = 256);
    // a pack with no blocks: offset 0 and count 0 together, never one without the other
    bad(&|p| p.count = 0);
    let props_only = PackRef { offset: 0, count: 0, ..good.clone() };
    assert!(props_only.valid());
    assert!(!PackRef { offset: crate::pack::offset(0) as u16, ..props_only.clone() }.valid(), "a range with no blocks");
    assert!(!PackRef { offset: 0, count: 1, ..props_only.clone() }.valid(), "blocks with no range");
    assert!(!PackRef { offset: 1, ..props_only }.valid());
}

#[test]
fn a_pack_list_is_capped_and_has_no_repeats() {
    let list: Vec<PackRef> = (0..MAX_PACKS as u16).map(|k| pack(&format!("pack-{k}"), k)).collect();
    assert!(sane_packs(&[]));
    assert!(sane_packs(&list));
    let mut long = list.clone();
    long.push(pack("one-more", 16));
    assert!(!sane_packs(&long));
    assert!(!sane_packs(&[pack("same", 0), pack("same", 1)]), "one id twice");
    assert!(!sane_packs(&[pack("one-one", 0), pack("two-two", 0)]), "one range twice");
    assert!(!sane_packs(&[PackRef { count: 0, ..pack("none", 0) }]), "a range with no blocks");
}

#[test]
fn packs_with_no_blocks_may_share_offset_zero() {
    let props = |id: &str| PackRef { offset: 0, count: 0, ..pack(id, 0) };
    assert!(sane_packs(&[props("props-one")]));
    assert!(sane_packs(&[props("props-one"), pack("cave-stone", 0), props("props-two")]));
    assert!(!sane_packs(&[props("props-one"), props("props-one")]), "one id twice");
    let m = ToClient::Packs { required: vec![props("props-one")] };
    assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
}

#[test]
fn pack_sources_are_held_to_limits_and_have_no_repeats() {
    assert!(source("cave-stone").valid());
    for bad in [
        PackSource { id: "ab".into(), ..source("cave-stone") },
        PackSource { id: "../cave".into(), ..source("cave-stone") },
        PackSource { version: "1/2".into(), ..source("cave-stone") },
        PackSource { version: String::new(), ..source("cave-stone") },
        PackSource { blake3: "AB".repeat(32), ..source("cave-stone") },
        PackSource { blake3: "ab".repeat(31), ..source("cave-stone") },
    ] {
        assert!(!bad.valid(), "{bad:?}");
    }
    let list: Vec<PackSource> = (0..MAX_PACKS).map(|k| source(&format!("pack-{k}"))).collect();
    assert!(sane_sources(&[]));
    assert!(sane_sources(&list));
    let mut long = list.clone();
    long.push(source("one-more"));
    assert!(!sane_sources(&long));
    assert!(!sane_sources(&[source("same"), PackSource { blake3: "cd".repeat(32), ..source("same") }]), "one id twice");
    assert!(!sane_sources(&[source("one-one"), PackSource { id: "two-two".into(), ..source("one-one") }]), "one hash twice");
}

#[test]
fn the_largest_packs_message_stays_a_frame() {
    let big = PackRef { id: "a".repeat(32), version: "9".repeat(32), blake3: "f".repeat(64), offset: u16::MAX, count: u16::MAX };
    let m = ToClient::Packs { required: vec![big.clone(); MAX_PACKS] };
    let bytes = encode(&m);
    assert!(bytes.len() < MAX_MESSAGE, "a full Packs is {} bytes", bytes.len());
    assert_eq!(decode::<ToClient>(&bytes).unwrap(), m);
    // Travel and Prepare carry the same list, without ranges
    let big_source = PackSource { id: big.id.clone(), version: big.version.clone(), blake3: big.blake3.clone() };
    let t = ToClient::Travel {
        url: "x".repeat(200),
        ticket: Some("t".repeat(2000)),
        arrive: [0.0; 3],
        motion: Motion::default(),
        frame: Frame::SAME,
        packs: vec![big_source.clone(); MAX_PACKS],
    };
    assert!(encode(&t).len() < MAX_MESSAGE);
    let p = ToClient::Prepare { url: "x".repeat(200), ticket: Some("t".repeat(2000)), frame: Frame::SAME, packs: vec![big_source; MAX_PACKS] };
    assert!(encode(&p).len() < MAX_MESSAGE);
    // a typical PackRef is under 100 bytes; the longest allowed is about 140
    assert!(encode(&pack("cave-stone", 0)).len() < 100);
    assert!(encode(&source("cave-stone")).len() < 100);
}

#[test]
fn protocol_is_22_and_welcome_carries_signed_packs() {
    assert_eq!(PROTOCOL, 22);
    let pack = |i: usize| PackUse {
        name: format!("pack-{i}"),
        publisher: "ab".repeat(32),
        version: 2,
        id: "cd".repeat(32),
        urls: vec!["https://example.org/packs".into()],
    };
    let two = ToClient::Welcome {
        you: 1,
        world: "yard".into(),
        palette: vec![],
        block_size: crate::BLOCK_M,
        bounds: Bounds::default(),
        spawn: [0.0; 3],
        settings: "{}".into(),
        name: "Sam".into(),
        signed_packs: vec![pack(1), pack(2)],
    };
    let bytes = encode(&two);
    let ToClient::Welcome { signed_packs: packs, .. } = decode::<ToClient>(&bytes).unwrap() else { panic!("not a Welcome") };
    assert_eq!(packs, vec![pack(1), pack(2)]);
    // the packs are the last field, so a Welcome's first bytes are as before
    assert_eq!(bytes[0], 0);
}

#[test]
fn light_changes_are_capped_and_held_to_fifteen() {
    let ok = LightChange { cell: [0; 3], sky: 15, block: 15 };
    assert!(sane_light_changes(&[]));
    assert!(sane_light_changes(&vec![ok; MAX_LIGHT_CHANGES]));
    assert!(!sane_light_changes(&vec![ok; MAX_LIGHT_CHANGES + 1]));
    // a value past 15 would spill into the other nibble of the chunk's byte
    assert!(!sane_light_changes(&[LightChange { sky: 16, ..ok }]));
    assert!(!sane_light_changes(&[LightChange { block: 16, ..ok }]));
    assert!(!sane_light_changes(&[LightChange { block: u8::MAX, ..ok }]));
    assert!(!sane_light_changes(&[ok, LightChange { sky: 200, ..ok }]), "one bad change refuses the list");
    // the largest a Light can be, with the biggest cells a world allows, stays a frame
    let far = LightChange { cell: [-((1 << 20) - 1), (1 << 20) - 1, -((1 << 20) - 1)], sky: 15, block: 15 };
    let bytes = encode(&ToClient::Light(vec![far; MAX_LIGHT_CHANGES]));
    assert!(bytes.len() < MAX_MESSAGE, "a full Light is {} bytes", bytes.len());
}

#[test]
fn welcome_packs_are_capped_and_held_to_the_pack_rules() {
    let pack = PackUse {
        name: "vox".into(),
        publisher: "ab".repeat(32),
        version: 2,
        id: "cd".repeat(32),
        urls: vec!["https://example.org/packs".into()],
    };
    assert!(sane_signed_packs(&[]));
    let many = |n: usize| -> Vec<PackUse> { (0..n).map(|i| PackUse { name: format!("vox-p{i}"), ..pack.clone() }).collect() };
    assert!(sane_signed_packs(&many(crate::signed_pack::MAX_WORLD_PACKS)));
    assert!(!sane_signed_packs(&many(crate::signed_pack::MAX_WORLD_PACKS + 1)));
    assert!(!sane_signed_packs(&[pack.clone(), pack.clone()]), "a name twice is refused");
    assert!(!sane_signed_packs(&[PackUse { urls: vec!["http://example.org/packs".into()], ..pack.clone() }]), "http is refused");
    assert!(!sane_signed_packs(&[PackUse { publisher: "AB".repeat(32), ..pack.clone() }]), "keys are lower-case hex");
    assert!(!sane_signed_packs(&[PackUse { id: "cd".repeat(31), ..pack.clone() }]), "an id is 64 hex digits");
    assert!(!sane_signed_packs(&[PackUse { name: "Vox".into(), ..pack.clone() }]), "names are checked");
    assert!(!sane_signed_packs(&[PackUse { urls: vec![format!("https://a.org/{}", "x".repeat(300))], ..pack.clone() }]), "urls are capped in length");
    // the largest list a server may send stays a frame
    let url = format!("https://{}", "a".repeat(248));
    let big = PackUse { urls: vec![url; crate::signed_pack::MAX_REF_URLS], ..pack.clone() };
    let welcome = ToClient::Welcome {
        you: 0,
        world: String::new(),
        palette: vec![],
        block_size: crate::BLOCK_M,
        bounds: Bounds::default(),
        spawn: [0.0; 3],
        settings: String::new(),
        name: String::new(),
        signed_packs: vec![big; crate::signed_pack::MAX_WORLD_PACKS],
    };
    let bytes = encode(&welcome);
    assert!(bytes.len() < MAX_MESSAGE, "a full Welcome is {} bytes", bytes.len());
    assert_eq!(decode::<ToClient>(&bytes).unwrap(), welcome);
}

#[test]
fn a_welcome_with_the_full_palette_fits_one_message() {
    // the palette a world sends is the base names and every shape variant, in id order (the
    // same list the server and the client build from data/blocks.json and data/shapes.json)
    let names = crate::palette_names_with(include_str!("../../../../data/blocks.json"), include_str!("../../../../data/shapes.json")).unwrap();
    let welcome = |palette: Vec<String>| ToClient::Welcome {
        you: 0,
        world: "void".into(),
        palette,
        block_size: crate::BLOCK_M,
        bounds: Bounds::default(),
        spawn: [0.0; 3],
        settings: String::new(),
        name: String::new(),
        signed_packs: vec![],
    };
    // n copies of the names, each copy's names told apart by a suffix
    let copies = |n: usize| -> Vec<String> { (0..n).flat_map(|k| names.iter().map(move |name| format!("{name}_{k}"))).collect() };
    let real = encode(&welcome(names.clone())).len();
    assert!(real < MAX_MESSAGE, "the full palette ({} names) is {real} bytes", names.len());
    // room to spare: twice the expanded palette
    let twice = encode(&welcome(copies(2))).len();
    assert!(twice < MAX_MESSAGE, "twice the palette ({} names) is {twice} bytes", names.len() * 2);
}

#[test]
fn garbage_is_an_error() {
    assert!(decode::<ToServer>(&[250, 1, 2]).is_err());
    assert!(decode::<ToClient>(&[]).is_err());
}

#[test]
fn truncated_voice_is_an_error() {
    // a cut-off packet must fail to decode, not come out as a short packet
    let bytes = encode(&ToServer::Voice(voice()));
    assert!(bytes.len() > 50);
    assert!(decode::<ToServer>(&bytes[..50]).is_err());

    let bytes = encode(&ToClient::Voice { player: 9, packet: voice() });
    assert!(bytes.len() > 50);
    assert!(decode::<ToClient>(&bytes[..50]).is_err());
}

#[test]
fn voice_with_the_wrong_length_decodes_but_is_not_valid() {
    // the length is checked after decoding: the packet itself is well formed
    let mut p = voice();
    p.data = vec![0x5a; VOICE_BYTES + 100];
    let bytes = encode(&ToServer::Voice(p.clone()));
    let back: ToServer = decode(&bytes).unwrap();
    assert_eq!(back, ToServer::Voice(p.clone()));
    assert!(!p.valid());
}

#[test]
fn state_changes_are_capped_and_fire_has_its_own_player() {
    let one = StateChange { cell: [0; 3], kind: 1, value: 1 };
    assert!(sane_changes(&vec![one; MAX_STATE_CHANGES]));
    assert!(!sane_changes(&vec![one; MAX_STATE_CHANGES + 1]));
    // the largest a State can be, with the biggest cells a world allows, stays a frame
    let far = StateChange { cell: [-((1 << 20) - 1), (1 << 20) - 1, -((1 << 20) - 1)], kind: 4, value: u16::MAX };
    let bytes = encode(&ToClient::State(vec![far; MAX_STATE_CHANGES]));
    assert!(bytes.len() < MAX_MESSAGE, "a full State is {} bytes", bytes.len());
    assert_ne!(FIRE_PLAYER, u32::MAX, "u32::MAX is the watchers' number");
}

#[test]
fn state_messages_are_never_dropped() {
    // nothing re-sends a state change, so a full queue drops the player rather than the
    // change (world.rs `send_to`); a pose or a keyframe is made up by the next one
    let one = StateChange { cell: [0; 3], kind: 1, value: 1 };
    assert!(!ToClient::State(vec![one]).droppable());
    assert!(!ToClient::ChunkState { key: ChunkKey([0; 3]), data: vec![1] }.droppable());
    // a dropped Ghost would draw a witness as a body for the whole session
    assert!(!ToClient::Ghost { player: 1 }.droppable());
    // nothing re-sends a health that did not change, so a dropped one would leave the hearts wrong
    assert!(!ToClient::Health { hp: 0, max: 20 }.droppable());
    // a dropped Elsewhere would draw a player across the edge in the wrong place
    assert!(!ToClient::Elsewhere { player: 1, offset: [0; 3] }.droppable());
    // an Appear or Gone is never re-sent, so a dropped one would leave an agent wrong for good
    assert!(!ToClient::Agents(vec![AgentChange::Gone { id: 1 }]).droppable());
}

#[test]
fn rights_are_capped_and_ordered() {
    let plot = PlotRect { x0: -8, z0: 0, x1: 8, z1: 8, mine: true };
    assert!(sane_rights(&[]));
    assert!(sane_rights(&[plot, PlotRect { x0: 4, z0: 4, x1: 4, z1: 4, mine: false }]));
    assert!(sane_rights(&vec![plot; MAX_RIGHTS_PLOTS]));
    assert!(!sane_rights(&vec![plot; MAX_RIGHTS_PLOTS + 1]));
    assert!(!sane_rights(&[PlotRect { x0: 9, ..plot }]), "x0 past x1");
    assert!(!sane_rights(&[PlotRect { z0: 9, ..plot }]), "z0 past z1");
    // the largest list stays a frame
    let far = PlotRect { x0: i32::MIN, z0: i32::MIN, x1: i32::MAX, z1: i32::MAX, mine: true };
    let bytes = encode(&ToClient::Rights { editor: true, plots: vec![far; MAX_RIGHTS_PLOTS] });
    assert!(bytes.len() < MAX_MESSAGE, "a full Rights is {} bytes", bytes.len());
}

#[test]
fn a_view_and_a_far_tile_from_the_network_are_held_to_limits() {
    let huge = View { centre: ChunkKey([1, 2, 3]), radius: u16::MAX, rings: u8::MAX, budget_kbps: u32::MAX };
    let v = huge.sane();
    assert_eq!((v.radius, v.rings), (MAX_VIEW_RADIUS, MAX_VIEW_RINGS));
    assert_eq!(v.centre, huge.centre);
    let fine = View { centre: ChunkKey([0; 3]), radius: 8, rings: 2, budget_kbps: 2000 };
    assert_eq!(fine.sane(), fine);
    assert!(far_tile_ok(MAX_FAR_DEPTH, &[0; 16]));
    assert!(!far_tile_ok(MAX_FAR_DEPTH + 1, &[]));
    assert!(!far_tile_ok(4, &vec![0; MAX_MESSAGE + 1]));
    assert_eq!(FAR_TILE, 1024, "256 m of quarter-metre blocks");
}

#[test]
fn a_look_round_trips_and_refuses_what_breaks_its_rules() {
    let hash = "a".repeat(64);
    let l = Look { model: "models/blue.glb".into(), wear: vec!["cowboy".into(), format!("vox-christmas:santa@{hash}")] };
    assert_eq!(Look::decode(&l.encode()), Some(l.clone()));
    let bad = |m: &str, wear: Vec<String>| Look::decode(&Look { model: m.into(), wear }.encode());
    assert!(bad("../x.glb", vec![]).is_none());
    assert!(bad("/etc/passwd.glb", vec![]).is_none());
    assert!(bad("models/blue.png", vec![]).is_none());
    assert!(bad("models/blue.glb", vec!["a".into(); 7]).is_none(), "seven worn");
    assert!(bad("models/blue.glb", vec!["x".repeat(200)]).is_none());
    assert!(bad("models/blue.glb", vec!["a\nb".into()]).is_none());
    assert!(bad("models/blue.glb", vec![String::new()]).is_none());
    assert!(Look::decode(&[0xff; 40]).is_none());
    assert!(Look::decode(&vec![0; LOOK_MAX + 1]).is_none());
    // a pack's character is allowed as the model
    assert!(bad(&format!("elf-pack:elf@{hash}"), vec![]).is_some());
}

#[test]
fn a_guests_look_keeps_the_model_and_nothing_worn() {
    let hash = "b".repeat(64);
    let sent = Look { model: "models/dog.glb".into(), wear: vec!["crown".into()] }.encode();
    assert_eq!(Look::from_guest(&sent), Look { model: "models/dog.glb".into(), wear: vec![] });
    let pack = Look { model: format!("elf-pack:elf@{hash}"), wear: vec![] }.encode();
    assert_eq!(Look::from_guest(&pack), Look::default(), "nothing vouches for a pack's character");
    assert_eq!(Look::from_guest(b"junk"), Look::default());
}

#[test]
fn the_protocol_is_22_with_server_built_looks() {
    assert_eq!(PROTOCOL, 22);
}

#[test]
fn a_pack_model_is_a_name_and_a_hash_never_a_path() {
    let hash = "a".repeat(64);
    let look = |m: &str| Look { model: m.into(), wear: vec![] }.encode();
    assert!(Look::decode(&look(&format!("vox-christmas:elf@{hash}"))).is_some());
    assert!(Look::decode(&look("../../x@.glb")).is_none());
    assert!(Look::decode(&look(&format!("/abs:x@{hash}"))).is_none());
    assert!(Look::decode(&look("models/blue.glb")).is_some());
}

fn combat_events() -> Vec<CombatEvent> {
    use crate::combat::Who;
    vec![
        CombatEvent::Hit { from: Who::Player(1), to: Who::Agent(9), amount: 3, kill: true, at: [16, -32, 48] },
        CombatEvent::AgentHp { id: 9, hp: 4, max: 10 },
        CombatEvent::Resources { stamina: 80, max: 100 },
        CombatEvent::Cooldown { id: "slash".into(), secs_x10: 15 },
        CombatEvent::Started { who: Who::Agent(9), id: "heavy_swing".into(), cast_x10: 6 },
        CombatEvent::Telegraph { shot_or_zone: 5, shape: TelegraphShape::Arc { deg: 90, reach_x4: 12 }, at: [1, 2, 3], yaw: 128, secs_x10: 8 },
        CombatEvent::Telegraph { shot_or_zone: 6, shape: TelegraphShape::Circle { r_x4: 20 }, at: [1, 2, 3], yaw: 0, secs_x10: 8 },
        CombatEvent::Telegraph { shot_or_zone: 7, shape: TelegraphShape::Line { len_x4: 40, w_x4: 4 }, at: [1, 2, 3], yaw: 64, secs_x10: 8 },
        CombatEvent::ShotGone { id: 3, at: [10, 20, 30], hit: true },
        CombatEvent::Refused { seq: 77, why: 2 },
        CombatEvent::Loot { item: "bone".into(), count: 2 },
        CombatEvent::Down { id: 9 },
        CombatEvent::Up { id: 9 },
    ]
}

#[test]
fn combat_messages_round_trip() {
    let ability = ToServer::Ability { id: "arrow".into(), aim: [1.5, 2.0, -3.0], target: Some(12), seq: 9 };
    assert_eq!(decode::<ToServer>(&encode(&ability)).unwrap(), ability);
    let none = ToServer::Ability { id: "slash".into(), aim: [0.0; 3], target: None, seq: 0 };
    assert_eq!(decode::<ToServer>(&encode(&none)).unwrap(), none);

    let events = combat_events();
    assert!(sane_combat(&events));
    for e in &events {
        let m = ToClient::Combat(vec![e.clone()]);
        assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
    }
    let all = ToClient::Combat(events);
    assert_eq!(decode::<ToClient>(&encode(&all)).unwrap(), all);

    let shots = vec![ShotState { id: 1, ability_kind: 0, at: [16, 32, 48], vel: [-5, 0, 9] }, ShotState { id: 2, ability_kind: 1, at: [0, 0, 0], vel: [i16::MIN, i16::MAX, 0] }];
    assert!(sane_shots(&shots));
    let m = ToClient::Shots(shots);
    assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
}

#[test]
fn a_combat_list_over_the_cap_is_refused() {
    let hp = CombatEvent::AgentHp { id: 1, hp: 1, max: 1 };
    assert!(sane_combat(&vec![hp.clone(); MAX_COMBAT_EVENTS]));
    assert!(!sane_combat(&vec![hp; MAX_COMBAT_EVENTS + 1]));
    let shot = ShotState { id: 1, ability_kind: 0, at: [0; 3], vel: [0; 3] };
    assert!(sane_shots(&vec![shot; MAX_SHOTS_SENT]));
    assert!(!sane_shots(&vec![shot; MAX_SHOTS_SENT + 1]));
}

#[test]
fn combat_ids_and_agent_ids_are_checked() {
    let cd = |id: &str| [CombatEvent::Cooldown { id: id.into(), secs_x10: 1 }];
    assert!(sane_combat(&cd("a_1")));
    assert!(sane_combat(&cd(&"a".repeat(MAX_COMBAT_ID))));
    assert!(!sane_combat(&cd(&"a".repeat(MAX_COMBAT_ID + 1))));
    assert!(!sane_combat(&cd("")));
    assert!(!sane_combat(&cd("Slash")));
    assert!(!sane_combat(&cd("a b")));
    assert!(!sane_combat(&[CombatEvent::Loot { item: "bad-id".into(), count: 1 }]));
    assert!(!sane_combat(&[CombatEvent::Down { id: 0 }]));
    assert!(!sane_combat(&[CombatEvent::Up { id: 0 }]));
}

#[test]
fn an_ability_needs_a_clean_id_and_a_finite_aim() {
    assert!(sane_ability("slash", &[1.0, 2.0, 3.0]));
    assert!(!sane_ability("slash", &[f32::NAN, 0.0, 0.0]));
    assert!(!sane_ability("slash", &[0.0, f32::INFINITY, 0.0]));
    assert!(!sane_ability("slash", &[0.0, 0.0, f32::NEG_INFINITY]));
    assert!(!sane_ability("", &[0.0; 3]));
    assert!(!sane_ability("Slash", &[0.0; 3]));
    assert!(!sane_ability(&"a".repeat(MAX_COMBAT_ID + 1), &[0.0; 3]));
}

#[test]
fn only_shots_of_the_combat_messages_may_be_dropped() {
    assert!(ToClient::Shots(vec![]).droppable());
    assert!(!ToClient::Combat(vec![]).droppable());
}

#[test]
fn the_last_older_variants_keep_their_numbers() {
    // pinned from the tree before `Ability`, `Combat` and `Shots` were appended: the variant's
    // index (postcard varint) is the first byte
    let order = encode(&ToServer::Order { agent: 5, order: 1 });
    let companions = encode(&ToClient::Companions(vec![]));
    let ability = encode(&ToServer::Ability { id: String::new(), aim: [0.0; 3], target: None, seq: 0 });
    let combat = encode(&ToClient::Combat(vec![]));
    let shots = encode(&ToClient::Shots(vec![]));
    assert_eq!(order, [28, 5, 1]);
    assert_eq!(companions, [42, 0]);
    assert_eq!(ability[0], order[0] + 1);
    assert_eq!(combat[0], companions[0] + 1);
    assert_eq!(shots[0], companions[0] + 2);
}

fn drops() -> Vec<DropChange> {
    vec![
        DropChange::Appear { drop: 7, item: "bone".into(), count: 3, at: [1.5, -2.0, 30.25] },
        DropChange::Gone { drop: 7 },
    ]
}

#[test]
fn item_messages_round_trip() {
    let msgs = [
        ToServer::EquipItem { item: "iron_sword".into() },
        ToServer::UnequipItem { slot: 2 },
        ToServer::UseItem { item: "bread".into() },
        ToServer::DropItem { item: "bone".into(), count: 5 },
        ToServer::Pickup { drop: 9 },
    ];
    for m in msgs {
        assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    }
    let bag = vec![ItemStack { id: "bone".into(), count: 2 }, ItemStack { id: "iron_sword".into(), count: 1 }];
    let equipped = vec![(0u8, "iron_sword".to_string())];
    assert!(sane_inventory(&bag, &equipped));
    let inv = ToClient::Inventory { coins: 120, bag, equipped };
    assert_eq!(decode::<ToClient>(&encode(&inv)).unwrap(), inv);
    let empty = ToClient::Inventory { coins: 0, bag: vec![], equipped: vec![] };
    assert_eq!(decode::<ToClient>(&encode(&empty)).unwrap(), empty);

    assert!(sane_drops(&drops()));
    let d = ToClient::Drops(drops());
    assert_eq!(decode::<ToClient>(&encode(&d)).unwrap(), d);
}

#[test]
fn an_inventory_over_the_caps_is_refused() {
    let stack = ItemStack { id: "bone".into(), count: 1 };
    assert!(sane_inventory(&vec![stack.clone(); MAX_BAG_STACKS], &[]));
    assert!(!sane_inventory(&vec![stack; MAX_BAG_STACKS + 1], &[]));
    let slots = |n: usize| (0..n).map(|i| (i as u8, "bone".to_string())).collect::<Vec<_>>();
    assert!(sane_inventory(&[], &slots(MAX_EQUIPPED)));
    assert!(!sane_inventory(&[], &slots(MAX_EQUIPPED + 1)));
}

#[test]
fn an_inventory_needs_slots_in_range_and_not_repeated() {
    let at = |slot: u8| [(slot, "bone".to_string())];
    assert!(sane_inventory(&[], &at(0)));
    assert!(sane_inventory(&[], &at(MAX_EQUIPPED as u8 - 1)));
    assert!(!sane_inventory(&[], &at(MAX_EQUIPPED as u8)));
    assert!(!sane_inventory(&[], &at(255)));
    let twice = [(1u8, "bone".to_string()), (1u8, "iron_sword".to_string())];
    assert!(!sane_inventory(&[], &twice), "one slot holds one item");
    assert!(sane_slot(0) && sane_slot(MAX_EQUIPPED as u8 - 1));
    assert!(!sane_slot(MAX_EQUIPPED as u8) && !sane_slot(255));
}

#[test]
fn a_drop_needs_a_clean_id_and_a_count_above_zero() {
    assert!(sane_drop_item("bone", 1));
    assert!(sane_drop_item("bone", u16::MAX));
    assert!(!sane_drop_item("bone", 0));
    assert!(!sane_drop_item("", 1));
    assert!(!sane_drop_item("Bone", 1));
    assert!(!sane_drop_item(&"a".repeat(MAX_ITEM_ID + 1), 1));
}

#[test]
fn an_inventory_needs_clean_ids_and_counts_above_zero() {
    let bag = |id: &str, count: u32| [ItemStack { id: id.into(), count }];
    assert!(sane_inventory(&bag("a_1", 1), &[]));
    assert!(sane_inventory(&bag(&"a".repeat(MAX_ITEM_ID), 1), &[]));
    assert!(!sane_inventory(&bag(&"a".repeat(MAX_ITEM_ID + 1), 1), &[]));
    assert!(!sane_inventory(&bag("", 1), &[]));
    assert!(!sane_inventory(&bag("Bone", 1), &[]));
    assert!(!sane_inventory(&bag("bo\nne", 1), &[]));
    assert!(!sane_inventory(&bag("bo\u{0}ne", 1), &[]));
    assert!(!sane_inventory(&bag("bone", 0), &[]));
    assert!(!sane_inventory(&[], &[(1, "bad id".to_string())]));
    assert!(!sane_inventory(&[], &[(1, "\u{7}".to_string())]));
    assert!(sane_item_id("bone"));
    assert!(!sane_item_id("bo-ne"));
}

#[test]
fn a_drop_list_is_checked() {
    let appear = |item: &str, count: u16, at: [f32; 3]| [DropChange::Appear { drop: 1, item: item.into(), count, at }];
    assert!(sane_drops(&appear("bone", 1, [0.0; 3])));
    assert!(!sane_drops(&appear("bone", 0, [0.0; 3])));
    assert!(!sane_drops(&appear("bone", 1, [f32::NAN, 0.0, 0.0])));
    assert!(!sane_drops(&appear("bone", 1, [0.0, f32::INFINITY, 0.0])));
    assert!(!sane_drops(&appear("bone", 1, [0.0, 0.0, f32::NEG_INFINITY])));
    assert!(!sane_drops(&appear("", 1, [0.0; 3])));
    assert!(!sane_drops(&appear("Bone", 1, [0.0; 3])));
    assert!(!sane_drops(&appear("bo\tne", 1, [0.0; 3])));
    assert!(!sane_drops(&appear(&"a".repeat(MAX_ITEM_ID + 1), 1, [0.0; 3])));
    let gone = DropChange::Gone { drop: 1 };
    assert!(sane_drops(&vec![gone.clone(); MAX_DROP_CHANGES]));
    assert!(!sane_drops(&vec![gone; MAX_DROP_CHANGES + 1]));
}

#[test]
fn item_messages_are_not_droppable() {
    // an `Appear` or `Gone` that is not sent again would leave a drop wrong for good
    assert!(!ToClient::Drops(drops()).droppable());
    assert!(!ToClient::Inventory { coins: 0, bag: vec![], equipped: vec![] }.droppable());
}

#[test]
fn the_item_variants_come_after_the_combat_ones() {
    // pinned: `EquipItem` through `Pickup` follow `Ability`, `Inventory` and `Drops` follow `Shots`
    let ability = encode(&ToServer::Ability { id: String::new(), aim: [0.0; 3], target: None, seq: 0 });
    let shots = encode(&ToClient::Shots(vec![]));
    let inv = encode(&ToClient::Inventory { coins: 0, bag: vec![], equipped: vec![] });
    let drops = encode(&ToClient::Drops(vec![]));
    assert_eq!(encode(&ToServer::EquipItem { item: String::new() })[0], ability[0] + 1);
    assert_eq!(encode(&ToServer::UnequipItem { slot: 0 })[0], ability[0] + 2);
    assert_eq!(encode(&ToServer::UseItem { item: String::new() })[0], ability[0] + 3);
    assert_eq!(encode(&ToServer::DropItem { item: String::new(), count: 1 })[0], ability[0] + 4);
    assert_eq!(encode(&ToServer::Pickup { drop: 0 })[0], ability[0] + 5);
    assert_eq!(inv[0], shots[0] + 1);
    assert_eq!(drops[0], shots[0] + 2);
}

fn quest_view(id: &str) -> QuestView {
    QuestView {
        id: id.into(),
        title: "The Crypt's Heart".into(),
        step_id: "boss".into(),
        step: 1,
        steps: 4,
        text: "Defeat the Crypt Lord.".into(),
        have: 0,
        need: 1,
        done: false,
        marker: Some([12.5, 3.0, -8.0]),
    }
}

#[test]
fn quests_round_trip() {
    let msg = ToClient::Quests(vec![quest_view("crypt_heart"), QuestView { marker: None, done: true, ..quest_view("other") }]);
    assert_eq!(decode::<ToClient>(&encode(&msg)).unwrap(), msg);
    let ToClient::Quests(v) = &msg else { unreachable!() };
    assert!(sane_quests(v));
    assert!(sane_quests(&[]));
    assert!(!msg.droppable(), "a quest list is not sent again until it changes");
}

#[test]
fn quests_come_after_the_item_variants() {
    // pinned: appended last, so the earlier variants keep their numbers
    assert_eq!(encode(&ToClient::Quests(vec![]))[0], encode(&ToClient::Drops(vec![]))[0] + 1);
}

#[test]
fn quests_are_checked() {
    let bad = |f: &dyn Fn(&mut QuestView)| {
        let mut q = quest_view("crypt_heart");
        f(&mut q);
        !sane_quests(&[q])
    };
    let many = |n: usize| (0..n).map(|i| quest_view(&format!("q{i}"))).collect::<Vec<_>>();
    assert!(sane_quests(&many(MAX_QUESTS)));
    assert!(!sane_quests(&many(MAX_QUESTS + 1)));
    // two quests with one id
    assert!(!sane_quests(&[quest_view("a"), quest_view("b"), quest_view("a")]));
    // ids and step ids are names of at most 32 characters
    assert!(bad(&|q| q.id = String::new()));
    assert!(bad(&|q| q.id = "Crypt".into()));
    assert!(bad(&|q| q.id = "a".repeat(MAX_QUEST_ID + 1)));
    assert!(bad(&|q| q.step_id = String::new()));
    assert!(bad(&|q| q.step_id = "bo ss".into()));
    assert!(bad(&|q| q.step_id = "a".repeat(MAX_QUEST_ID + 1)));
    assert!(!bad(&|q| q.step_id = "a".repeat(MAX_QUEST_ID)));
    // strings: length and control characters
    assert!(bad(&|q| q.title = String::new()));
    assert!(bad(&|q| q.title = "t".repeat(crate::quest::MAX_TITLE + 1)));
    assert!(!bad(&|q| q.title = "é".repeat(crate::quest::MAX_TITLE)));
    assert!(bad(&|q| q.title = "The\u{1b}Crypt".into()));
    assert!(bad(&|q| q.text = String::new()));
    assert!(bad(&|q| q.text = "t".repeat(crate::quest::MAX_TEXT + 1)));
    assert!(bad(&|q| q.text = "line\nbreak".into()));
    // steps
    assert!(bad(&|q| q.step = q.steps));
    assert!(bad(&|q| q.steps = 0));
    assert!(bad(&|q| q.steps = crate::quest::MAX_STEPS as u8 + 1));
    // progress
    assert!(bad(&|q| q.have = 2));
    assert!(bad(&|q| q.need = crate::quest::MAX_COUNT as u16 + 1));
    // markers
    assert!(bad(&|q| q.marker = Some([f32::NAN, 0.0, 0.0])));
    assert!(bad(&|q| q.marker = Some([0.0, f32::INFINITY, 0.0])));
    assert!(bad(&|q| q.marker = Some([0.0, 0.0, f32::NEG_INFINITY])));
    assert!(bad(&|q| q.marker = Some([1e38, 0.0, 0.0])));
    assert!(bad(&|q| q.marker = Some([0.0, -(crate::quest::MAX_COORD as f32) * 2.0, 0.0])));
    assert!(!bad(&|q| q.marker = Some([crate::quest::MAX_COORD as f32, -(crate::quest::MAX_COORD as f32), 0.0])));
    // one bad quest refuses the list whole
    assert!(!sane_quests(&[quest_view("a"), QuestView { step_id: "Boss".into(), ..quest_view("b") }]));
}

#[test]
fn quests_sixteen_of_the_longest_fit_in_a_message() {
    // four bytes a character is the worst case for the strings
    let q = QuestView {
        id: "a".repeat(MAX_QUEST_ID),
        title: "𝔸".repeat(crate::quest::MAX_TITLE),
        step_id: "b".repeat(MAX_QUEST_ID),
        text: "𝔸".repeat(crate::quest::MAX_TEXT),
        have: 999,
        need: 999,
        ..quest_view("x")
    };
    let all: Vec<_> = (0..MAX_QUESTS).map(|i| QuestView { id: format!("{i:0>32}"), ..q.clone() }).collect();
    assert!(sane_quests(&all));
    let bytes = encode(&ToClient::Quests(all));
    assert!(bytes.len() < MAX_MESSAGE, "{} bytes", bytes.len());
}

fn cmd(dir: [i8; 2], flags: u8) -> MoveCmd {
    MoveCmd { dir, flags }
}

#[test]
fn wire_input_and_moved_come_last() {
    // pinned: `Input` follows `Pickup` and `Moved` follows `Quests`, so nothing before them moves
    let pickup = encode(&ToServer::Pickup { drop: 0 })[0];
    let input = ToServer::Input { first: 7, cmds: vec![cmd([127, 0], MoveCmd::RUN), cmd([-5, 90], MoveCmd::JUMP | MoveCmd::FLY)] };
    assert_eq!(encode(&input)[0], pickup + 1);
    let quests = encode(&ToClient::Quests(vec![]))[0];
    let moved = ToClient::Moved { seq: 9, at: [1.5, -2.0, 300.25], vy: -3.5, move_v: [0.5, 1.0], grounded: true };
    assert_eq!(encode(&moved)[0], quests + 1);
    assert_eq!(decode::<ToServer>(&encode(&input)).unwrap(), input);
    assert_eq!(decode::<ToClient>(&encode(&moved)).unwrap(), moved);
}

#[test]
fn wire_moved_is_droppable_and_input_is_small() {
    // the next `Moved` replaces a missed one
    assert!(ToClient::Moved { seq: 0, at: [0.0; 3], vy: 0.0, move_v: [0.0; 2], grounded: false }.droppable());
    let full = ToServer::Input { first: u32::MAX, cmds: vec![cmd([127, 127], 31); MAX_INPUT_CMDS] };
    assert!(encode(&full).len() < 64, "{} bytes", encode(&full).len());
}

#[test]
fn wire_sane_input_checks_every_field_of_a_command() {
    assert!(sane_input(&[]));
    assert!(sane_input(&[cmd([0, 0], 0); MAX_INPUT_CMDS]));
    assert!(!sane_input(&[cmd([0, 0], 0); MAX_INPUT_CMDS + 1]));
    // what `quantise` makes is allowed, a full diagonal included
    for dir in [[1.0, 0.0], [0.0, -1.0], [0.7, 0.7], [-0.7, -0.7], [1.0, 1.0], [0.0, 0.0]] {
        assert!(sane_input(&[cmd(MoveCmd::quantise(dir), 31)]), "{dir:?}");
    }
    assert!(!sane_input(&[cmd([-128, 0], 0)]), "-128 is never made by quantise");
    assert!(!sane_input(&[cmd([0, -128], 0)]));
    assert!(!sane_input(&[cmd([127, 127], 0)]), "longer than a full ask");
    assert!(!sane_input(&[cmd([0, 0], 32)]), "an unknown flag");
    assert!(!sane_input(&[cmd([0, 0], 0x80)]));
    assert!(!sane_input(&[cmd([0, 0], 0), cmd([0, 0], 64)]), "one bad command fails the list");
}

#[test]
fn wire_pose_blob_at_reads_and_writes_the_first_twelve_bytes() {
    // a pose as the client writes it: postcard of (at, yaw, pose)
    #[derive(Serialize)]
    struct Placed {
        at: [f32; 3],
        yaw: f32,
        pose: Vec<u8>,
    }
    let at = [12.5, -3.25, 1000.0];
    let mut blob = postcard::to_stdvec(&Placed { at, yaw: 0.5, pose: vec![1, 2, 3] }).unwrap();
    assert_eq!(pose_blob_at(&blob), Some(at));
    let tail = blob[12..].to_vec();
    assert!(set_pose_blob_at(&mut blob, [1.0, 2.0, 3.0]));
    assert_eq!(pose_blob_at(&blob), Some([1.0, 2.0, 3.0]));
    assert_eq!(&blob[12..], &tail[..], "only the first 12 bytes change");
    // the same layout decoded with serde
    #[derive(serde::Deserialize)]
    struct Head {
        at: [f32; 3],
    }
    let head: Head = postcard::take_from_bytes(&blob).unwrap().0;
    assert_eq!(head.at, [1.0, 2.0, 3.0]);
    // a short blob is not read or written
    assert_eq!(pose_blob_at(&[0; 11]), None);
    let mut short = [7u8; 11];
    assert!(!set_pose_blob_at(&mut short, at));
    assert_eq!(short, [7u8; 11]);
    assert_eq!(pose_blob_at(&[0; 12]), Some([0.0; 3]));
    // a position from the network that is not a number is not read
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for i in 0..3 {
            let mut at = [1.0; 3];
            at[i] = bad;
            let mut b = [0u8; 12];
            assert!(set_pose_blob_at(&mut b, at));
            assert_eq!(pose_blob_at(&b), None, "{at:?}");
        }
    }
}
