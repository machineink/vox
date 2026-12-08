use super::*;

/// A blob from `(run length, value)` pairs, written the way `encode` writes them.
fn blob(runs: &[(usize, u8)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(n, v) in runs {
        varint(&mut out, n as u32);
        out.push(v);
    }
    out
}

fn round_trip(l: &ChunkLight) -> ChunkLight {
    let bytes = l.encode();
    let back = ChunkLight::decode(&bytes).expect("own encoding decodes");
    assert_eq!(back.encode(), bytes, "the encoding is stable");
    back
}

/// A small deterministic generator for the test fields (no crate rng in vox-core).
fn lcg(seed: u64) -> impl FnMut() -> u8 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as u8
    }
}

#[test]
fn nibbles_pack_and_unpack() {
    let mut l = ChunkLight::uniform(15, 0);
    l.set(5, 3, 12);
    assert_eq!(l.get(5), (3, 12));
    assert_eq!(l.get(6), (15, 0));
    l.set(5, 15, 15);
    assert_eq!(l.get(5), (15, 15));
    // out-of-range values are clamped, so they never spill into the other nibble
    l.set(7, 99, 200);
    assert_eq!(l.get(7), (15, 15));
}

#[test]
fn uniform_round_trip_stays_uniform() {
    let open = ChunkLight::uniform(15, 0);
    let back = round_trip(&open);
    assert!(back.is_uniform());
    assert_eq!(back.get(0), (15, 0));
    assert_eq!(back.get((VOL - 1) as u16), (15, 0));
    // one run of VOL cells: the varint 32768 (three bytes) and the value
    assert_eq!(open.encode(), vec![0x80, 0x80, 0x02, 0xF0]);
}

#[test]
fn set_that_matches_uniform_stays_uniform() {
    let mut l = ChunkLight::uniform(0, 0);
    l.set(100, 0, 0);
    assert!(l.is_uniform());
    l.set(100, 0, 7);
    assert!(!l.is_uniform());
    assert_eq!(l.get(100), (0, 7));
    assert_eq!(l.get(101), (0, 0));
}

#[test]
fn dense_round_trip_is_exact() {
    let mut l = ChunkLight::uniform(15, 0);
    for i in (0..VOL).step_by(37) {
        l.set(i as u16, (i % 16) as u8, (i / 37 % 16) as u8);
    }
    assert!(!l.is_uniform());
    let back = round_trip(&l);
    assert_eq!(back, l);
    for i in 0..VOL {
        assert_eq!(back.get(i as u16), l.get(i as u16));
    }
}

#[test]
fn a_daylight_shaft_encodes_in_runs() {
    // dark below cell 10240 (y < 10), open sky above: two runs. 10240 is two varint bytes and
    // 22528 three, so 2 + 1 + 3 + 1 = 7 bytes
    let mut l = ChunkLight::uniform(0, 0);
    for i in 10240..VOL {
        l.set(i as u16, 15, 0);
    }
    let bytes = l.encode();
    assert_eq!(bytes.len(), 7);
    assert_eq!(round_trip(&l), l);
}

#[test]
fn decode_accepts_runs_of_one_value_as_uniform() {
    let l = ChunkLight::decode(&blob(&[(VOL - 1, 7), (1, 7)])).expect("one value in two runs");
    assert!(l.is_uniform());
    assert_eq!(l.get(0), (0, 7));
}

#[test]
fn worst_case_fits_the_limit() {
    // every cell differs from the next: VOL runs of one cell, exactly MAX_LIGHT_BLOB bytes
    let mut l = ChunkLight::uniform(0, 0);
    for i in (1..VOL).step_by(2) {
        l.set(i as u16, 1, 0);
    }
    let bytes = l.encode();
    assert_eq!(bytes.len(), MAX_LIGHT_BLOB);
    assert_eq!(round_trip(&l), l);
}

#[test]
fn refuses_a_short_blob() {
    assert_eq!(ChunkLight::decode(&[]).unwrap_err(), LightError::Short);
    assert_eq!(ChunkLight::decode(&blob(&[(VOL - 1, 0)])).unwrap_err(), LightError::Short);
    assert_eq!(ChunkLight::decode(&blob(&[(100, 0), (100, 1)])).unwrap_err(), LightError::Short);
}

#[test]
fn refuses_a_long_blob() {
    assert_eq!(ChunkLight::decode(&blob(&[(VOL + 1, 0)])).unwrap_err(), LightError::Long);
    // a run that goes past the cells left, after the others have covered most of them
    assert_eq!(ChunkLight::decode(&blob(&[(VOL - 1, 1), (2, 2)])).unwrap_err(), LightError::Long);
}

#[test]
fn refuses_a_zero_run() {
    assert_eq!(ChunkLight::decode(&blob(&[(0, 0), (VOL, 0)])).unwrap_err(), LightError::Zero);
    assert_eq!(ChunkLight::decode(&blob(&[(VOL, 0), (0, 0)])).unwrap_err(), LightError::Trailing);
}

#[test]
fn refuses_trailing_bytes() {
    let mut one = blob(&[(VOL, 3)]);
    one.push(0x00);
    assert_eq!(ChunkLight::decode(&one).unwrap_err(), LightError::Trailing);
    // the start of another run is trailing too, even when it is cut short
    let mut cut = blob(&[(VOL, 3)]);
    cut.push(0x80);
    assert_eq!(ChunkLight::decode(&cut).unwrap_err(), LightError::Trailing);
}

#[test]
fn refuses_a_blob_too_big_before_reading_it() {
    let big = vec![0x01u8; MAX_LIGHT_BLOB + 1];
    assert_eq!(ChunkLight::decode(&big).unwrap_err(), LightError::TooBig);
}

#[test]
fn refuses_a_malformed_run() {
    // a run with no value byte
    let mut cut = Vec::new();
    varint(&mut cut, 5);
    assert_eq!(ChunkLight::decode(&cut).unwrap_err(), LightError::Bad);
    // a varint in a longer form than it needs (1 written as two bytes)
    assert_eq!(ChunkLight::decode(&[0x81, 0x00, 0x00]).unwrap_err(), LightError::Bad);
    // a varint that runs off the end of the blob
    assert_eq!(ChunkLight::decode(&[0x80]).unwrap_err(), LightError::Bad);
}

#[test]
fn encode_then_decode_is_the_identity_over_some_fields() {
    let mut fields: Vec<ChunkLight> = Vec::new();

    // open sky above a dark band, as a chunk under the ground's surface
    let mut shaft = ChunkLight::uniform(0, 0);
    for i in 10240..VOL {
        shaft.set(i as u16, 15, 0);
    }
    fields.push(shaft);

    // a lamp's block light, falling by one a block in Manhattan distance
    let mut halo = ChunkLight::uniform(0, 0);
    for i in 0..VOL {
        let (x, y, z) = (i % 32, i / 1024, (i / 32) % 32);
        let d = x.abs_diff(16) + y.abs_diff(12) + z.abs_diff(16);
        let b = 15usize.saturating_sub(d) as u8;
        if b > 0 {
            halo.set(i as u16, 0, b);
        }
    }
    fields.push(halo);

    // noise in both nibbles: the worst case for runs
    let mut next = lcg(7);
    let mut noisy = ChunkLight::uniform(0, 0);
    for i in 0..VOL {
        let v = next();
        noisy.set(i as u16, v >> 4, v & 0x0F);
    }
    fields.push(noisy);

    // one cell off a uniform chunk
    let mut one_off = ChunkLight::uniform(15, 0);
    one_off.set(12345, 2, 9);
    fields.push(one_off);

    // stripes of three values, repeating every three cells
    let mut stripes = ChunkLight::uniform(0, 0);
    for i in 0..VOL {
        stripes.set(i as u16, (i % 3) as u8, 0);
    }
    fields.push(stripes);

    for f in &fields {
        let back = round_trip(f);
        assert_eq!(&back, f);
        for i in 0..VOL {
            assert_eq!(back.get(i as u16), f.get(i as u16));
        }
    }
}
