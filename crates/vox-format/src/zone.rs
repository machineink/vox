//! A zone (16 × 16 chunk columns, 512 blocks or 128 m across) as one blob. Zones are the unit of storage
//! and hashing; [`crate::region`]s group them, 32 × 32 to a region.
//!
//! ```text
//! "VOXR"        magic (zones were called regions when the format was made; the bytes stay,
//!               so every blob already stored keeps its hash)
//! u16           format version: 1 (chunks only), 2 (chunks and entities) or 3 (chunks,
//!               entities and light)
//! i32, i32      zone key (x, z, in zones)
//! u16           block palette version (which list of blocks the ids refer to)
//! u32           chunks
//! u32           compressed length of the chunk section
//! [u8]          zstd frame: for each chunk, in (y, z, x) order:
//!                   varint chunk x, z within the zone (0-15), varint chunk y (zigzag)
//!                   varint chunk version, varint length, the run-length bytes
//! -- versions 2 and 3, after the chunk section --
//! u32           entities
//! u32           compressed length of the entity section
//! [u8]          zstd frame: for each entity, in id order:
//!                   u32 entity id, u16 name length, the name ("vox::Portal"),
//!                   u16 component version, u32 length, the postcard bytes of the Component
//! -- version 3 only, after the entity section --
//! u32           lit chunks
//! u32           compressed length of the light section
//! [u8]          zstd frame: for each lit chunk, in (y, z, x) order:
//!                   varint chunk x, z within the zone (0-15), varint chunk y (zigzag)
//!                   varint length, the chunk's light (vox-core's `ChunkLight::encode`)
//! ```
//!
//! Light is stored only for chunks the chunk section holds. A version 1 or 2 blob has no light
//! section and reads with no light.
//!
//! The hash (BLAKE3, first 16 bytes) is over the header and the *uncompressed* data, so
//! compressing differently doesn't change a zone's identity. A version 1 hash covers the header
//! and the chunk records, as it did before entities existed. A version 2 hash also covers the
//! entity count and the uncompressed entity records. A version 3 hash also covers the light count
//! and the uncompressed light records. Versions 1 and 2 hash exactly as they did before version 3,
//! so every stored blob keeps its hash. Reading is safe on untrusted input: sizes are checked
//! before anything is allocated, decompression stops at a cap, and every chunk, entity and light
//! record goes through its bounds-checked decoder and validation.

use std::collections::BTreeSet;

use vox_core::{
    Chunk, ChunkKey,
    entity::{Component, EntityId},
    light::ChunkLight,
    wire,
};

use crate::{Error, err, store::Hash};

/// Kept from when zones were called regions: changing it would change every stored hash.
const MAGIC: &[u8; 4] = b"VOXR";
/// The format new zones are written in. Versions 1 and 2 are still read.
pub const FORMAT_VERSION: u16 = VERSION_LIGHT;
/// The format before zones carried entities; still read, and written back unchanged.
const VERSION_CHUNKS_ONLY: u16 = 1;
/// The format that added entities; still read, and written back unchanged (it has no light).
const VERSION_ENTITIES: u16 = 2;
/// The format that added each chunk's light.
const VERSION_LIGHT: u16 = 3;
/// Chunk columns along each side of a zone.
pub const ZONE_CHUNKS: i32 = 16;
/// Most chunks a zone may hold (16 × 16 columns, 16 chunks tall).
pub const MAX_CHUNKS: u32 = 16 * 16 * 16;
/// Most bytes a zone's chunk data may decompress to (a run-length chunk is at most about
/// 6 bytes a block in the worst case; real ones are under 1 KB).
pub const MAX_DATA: usize = 64 << 20;
/// Most entities a zone may hold.
pub const MAX_ZONE_ENTITIES: u32 = 4_000;
/// Longest component name a record may carry, in bytes.
pub const MAX_ENTITY_NAME: usize = 64;
/// Largest postcard payload one entity may be, in bytes.
pub const MAX_ENTITY_BYTES: usize = 64 << 10;
/// Most bytes a zone's entity records may decompress to.
pub const MAX_ENTITY_DATA: usize = 64 << 20;
/// Most bytes a zone's light records may decompress to (as the other sections' caps).
pub const MAX_LIGHT_DATA: usize = 64 << 20;
/// Fixed bytes of one entity record before its name and payload: id, name length, component
/// version, payload length. A count the section cannot hold is refused before allocating.
const RECORD_MIN: usize = 4 + 2 + 2 + 4;
/// Fixed bytes of one light record before its light: a one-byte varint each for the chunk's x, z
/// and y and for the light's length, then a light blob of at least four bytes (one run covering
/// the chunk: a varint of 32,768 and its value).
const LIGHT_RECORD_MIN: usize = 3 + 1 + 4;
const HEADER: usize = 4 + 2 + 4 + 4 + 2 + 4 + 4;
/// Each section after the chunks starts with its own header: its count and its compressed length.
const SECTION_HEADER: usize = 4 + 4;

/// Which zone: chunk columns `x * 16 .. x * 16 + 16` and the same along z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct ZoneKey {
    pub x: i32,
    pub z: i32,
}

impl std::fmt::Display for ZoneKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}_{}", self.x, self.z)
    }
}

impl ZoneKey {
    /// From its `x_z` name (as in a manifest).
    pub fn parse(s: &str) -> Option<ZoneKey> {
        let (x, z) = s.split_once('_')?;
        Some(ZoneKey { x: x.parse().ok()?, z: z.parse().ok()? })
    }
}

/// The zone a chunk is in.
pub fn zone_of(k: ChunkKey) -> ZoneKey {
    ZoneKey { x: k.0[0].div_euclid(ZONE_CHUNKS), z: k.0[2].div_euclid(ZONE_CHUNKS) }
}

/// A zone's chunks and entities, ready to write or just read.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub key: ZoneKey,
    pub palette_version: u16,
    /// (chunk, its version, its run-length bytes), any order (written sorted)
    pub chunks: Vec<(ChunkKey, u32, Vec<u8>)>,
    /// The entities in this zone, any order (written sorted by id). Only a version 2 or 3 zone
    /// can hold any.
    pub entities: Vec<(EntityId, Component)>,
    /// Each lit chunk's light as [`ChunkLight::encode`] writes it, any order (written sorted by
    /// chunk). Kept as bytes, as the chunks are, so a read zone costs its compressed size, not
    /// 32 KiB a dense chunk; [`Zone::decode_light`] makes them [`ChunkLight`]s. `Some` in a version
    /// 3 zone, which always says what its light is (an empty list when none); `None` in a version 1
    /// or 2 zone, which has no light section. Only chunks the zone holds can be lit.
    pub light: Option<Vec<(ChunkKey, Vec<u8>)>>,
    /// The format this zone is written in: [`FORMAT_VERSION`] when made here. An older blob keeps
    /// its own version (1 or 2) and its hash; it reads with no light, and 1 has no entities.
    pub version: u16,
}

impl Zone {
    /// A zone from chunks (encoded with vox-core's run-length encoding), with no entities and no
    /// light yet.
    pub fn from_chunks<'a>(key: ZoneKey, palette_version: u16, chunks: impl IntoIterator<Item = (ChunkKey, &'a Chunk)>) -> Zone {
        let chunks = chunks.into_iter().filter(|(_, c)| !c.is_empty()).map(|(k, c)| (k, c.version, c.encode())).collect();
        Zone { key, palette_version, chunks, entities: Vec::new(), light: Some(Vec::new()), version: FORMAT_VERSION }
    }

    /// The chunks, decoded.
    pub fn decode_chunks(&self) -> Result<Vec<(ChunkKey, Chunk)>, Error> {
        self.chunks.iter().map(|(k, v, d)| Chunk::decode(d, *v).map(|c| (*k, c)).map_err(Error)).collect()
    }

    /// The light, decoded: empty for a version 1 or 2 zone. A zone read here has passed the
    /// same checks, so this only fails on a zone built by hand with bad bytes.
    pub fn decode_light(&self) -> Result<Vec<(ChunkKey, ChunkLight)>, Error> {
        self.light
            .iter()
            .flatten()
            .map(|(k, b)| ChunkLight::decode(b).map(|l| (*k, l)).map_err(|e| Error(format!("chunk {:?}'s light: {e}", k.0))))
            .collect()
    }

    fn sorted(&self) -> Vec<&(ChunkKey, u32, Vec<u8>)> {
        let mut v: Vec<_> = self.chunks.iter().collect();
        v.sort_by_key(|(k, _, _)| (k.0[1], k.0[2], k.0[0]));
        v
    }

    /// Refuses what this zone's format cannot hold, before anything is written or hashed.
    fn check(&self) -> Result<(), Error> {
        match self.version {
            VERSION_CHUNKS_ONLY if !self.entities.is_empty() => return err("a version 1 zone can't hold entities"),
            VERSION_CHUNKS_ONLY | VERSION_ENTITIES if self.light.is_some() => {
                return err(format!("a version {} zone can't hold light", self.version));
            }
            VERSION_LIGHT if self.light.is_none() => return err("a version 3 zone must say what its light is (an empty list if none)"),
            VERSION_CHUNKS_ONLY | VERSION_ENTITIES | VERSION_LIGHT => {}
            v => return err(format!("can't write zone format {v}")),
        }
        if self.entities.len() as u32 > MAX_ZONE_ENTITIES {
            return err("too many entities for a zone");
        }
        Ok(())
    }

    fn header(&self, chunks: u32, compressed: u32) -> Vec<u8> {
        let mut h = Vec::with_capacity(HEADER);
        h.extend_from_slice(MAGIC);
        h.extend_from_slice(&self.version.to_le_bytes());
        h.extend_from_slice(&self.key.x.to_le_bytes());
        h.extend_from_slice(&self.key.z.to_le_bytes());
        h.extend_from_slice(&self.palette_version.to_le_bytes());
        h.extend_from_slice(&chunks.to_le_bytes());
        h.extend_from_slice(&compressed.to_le_bytes());
        h
    }

    /// The uncompressed chunk data, in the order written.
    fn data(&self) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        for (k, version, bytes) in self.sorted() {
            if zone_of(*k) != self.key {
                return err(format!("chunk {:?} isn't in zone {}", k.0, self.key));
            }
            varint(&mut out, k.0[0].rem_euclid(ZONE_CHUNKS) as u32);
            varint(&mut out, k.0[2].rem_euclid(ZONE_CHUNKS) as u32);
            varint(&mut out, zigzag(k.0[1]));
            varint(&mut out, *version);
            varint(&mut out, bytes.len() as u32);
            out.extend_from_slice(bytes);
        }
        Ok(out)
    }

    /// The uncompressed entity records, sorted by id. Each value is validated here, so an
    /// invalid entity is never written or hashed.
    fn entity_data(&self) -> Result<Vec<u8>, Error> {
        let mut sorted: Vec<&(EntityId, Component)> = self.entities.iter().collect();
        sorted.sort_by_key(|(id, _)| id.0);
        if sorted.windows(2).any(|w| w[0].0 == w[1].0) {
            return err("an entity id is listed twice");
        }
        let mut out = Vec::new();
        for (id, c) in sorted {
            c.validate().map_err(|e| Error(format!("entity {}: {e}", id.0)))?;
            let name = c.name();
            let payload = wire::encode(c);
            if payload.len() > MAX_ENTITY_BYTES {
                return err(format!("entity {} is too big", id.0));
            }
            out.extend_from_slice(&id.0.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&c.version().to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&payload);
            // decode refuses a section this big, so refuse to write one: what encodes must decode
            if out.len() > MAX_ENTITY_DATA {
                return err("the zone's entities are too big to decode");
            }
        }
        Ok(out)
    }

    /// The uncompressed light records, sorted by chunk. Each must be a chunk this zone holds,
    /// listed once, and its bytes must be a light vox-core decodes, so what is written reads back.
    fn light_data(&self) -> Result<Vec<u8>, Error> {
        let held: BTreeSet<ChunkKey> = self.chunks.iter().map(|(k, _, _)| *k).collect();
        let mut sorted: Vec<&(ChunkKey, Vec<u8>)> = self.light.iter().flatten().collect();
        sorted.sort_by_key(|(k, _)| (k.0[1], k.0[2], k.0[0]));
        if sorted.windows(2).any(|w| w[0].0 == w[1].0) {
            return err("a chunk's light is listed twice");
        }
        let mut out = Vec::new();
        for (k, bytes) in sorted {
            if zone_of(*k) != self.key || !held.contains(k) {
                return err(format!("light for chunk {:?}, which zone {} doesn't hold", k.0, self.key));
            }
            ChunkLight::decode(bytes).map_err(|e| Error(format!("chunk {:?}'s light: {e}", k.0)))?;
            varint(&mut out, k.0[0].rem_euclid(ZONE_CHUNKS) as u32);
            varint(&mut out, k.0[2].rem_euclid(ZONE_CHUNKS) as u32);
            varint(&mut out, zigzag(k.0[1]));
            varint(&mut out, bytes.len() as u32);
            out.extend_from_slice(bytes);
            // decode refuses a section this big, so refuse to write one
            if out.len() > MAX_LIGHT_DATA {
                return err("the zone's light is too big to decode");
            }
        }
        Ok(out)
    }

    /// The zone's identity: its hash (the same however it's compressed).
    pub fn hash(&self) -> Result<Hash, Error> {
        self.check()?;
        let data = self.data()?;
        let mut h = blake3::Hasher::new();
        h.update(&self.header(self.chunks.len() as u32, 0));
        h.update(&data);
        if self.version >= VERSION_ENTITIES {
            // the count is fixed-width, so the records after it can't be mistaken for chunk data
            h.update(&(self.entities.len() as u32).to_le_bytes());
            h.update(&self.entity_data()?);
        }
        if self.version >= VERSION_LIGHT {
            // the same shape as the entities: a fixed-width count, then the records
            h.update(&(self.light.as_ref().map_or(0, Vec::len) as u32).to_le_bytes());
            h.update(&self.light_data()?);
        }
        Ok(Hash::from_blake3(h.finalize()))
    }

    /// The blob, and its hash.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode(&self) -> Result<(Vec<u8>, Hash), Error> {
        self.check()?;
        if self.chunks.len() as u32 > MAX_CHUNKS {
            return err("too many chunks for a zone");
        }
        let data = self.data()?;
        let packed = zstd::bulk::compress(&data, 9)?;
        let mut out = self.header(self.chunks.len() as u32, packed.len() as u32);
        out.extend_from_slice(&packed);
        if self.version >= VERSION_ENTITIES {
            let packed_entities = zstd::bulk::compress(&self.entity_data()?, 9)?;
            out.extend_from_slice(&(self.entities.len() as u32).to_le_bytes());
            out.extend_from_slice(&(packed_entities.len() as u32).to_le_bytes());
            out.extend_from_slice(&packed_entities);
        }
        if self.version >= VERSION_LIGHT {
            let packed_light = zstd::bulk::compress(&self.light_data()?, 9)?;
            out.extend_from_slice(&(self.light.as_ref().map_or(0, Vec::len) as u32).to_le_bytes());
            out.extend_from_slice(&(packed_light.len() as u32).to_le_bytes());
            out.extend_from_slice(&packed_light);
        }
        Ok((out, self.hash()?))
    }

    /// Read a blob (from storage or from anyone): checked, never panics.
    pub fn decode(blob: &[u8]) -> Result<Zone, Error> {
        if blob.len() < HEADER || &blob[..4] != MAGIC {
            return err("not a zone");
        }
        let u16_at = |i: usize| u16::from_le_bytes([blob[i], blob[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes([blob[i], blob[i + 1], blob[i + 2], blob[i + 3]]);
        let version = u16_at(4);
        if !(VERSION_CHUNKS_ONLY..=VERSION_LIGHT).contains(&version) {
            return err(format!("zone format {version}, this build reads {VERSION_CHUNKS_ONLY} to {VERSION_LIGHT}"));
        }
        let key = ZoneKey { x: u32_at(6) as i32, z: u32_at(10) as i32 };
        let palette_version = u16_at(14);
        let count = u32_at(16);
        let compressed = u32_at(20) as usize;
        if count > MAX_CHUNKS {
            return err("too many chunks");
        }
        let len_err = || Error("the zone's length is wrong".into());
        // checked, not wrapping: on wasm32 a usize is 32 bits, so a crafted length must not wrap
        let chunks_end = HEADER.checked_add(compressed).ok_or_else(len_err)?;
        // The sections after the chunks, each a count and a compressed length and then its zstd
        // frame. Each length is checked against the blob before anything is read from it.
        let section = |at: usize| -> Result<(u32, std::ops::Range<usize>), Error> {
            let body = at.checked_add(SECTION_HEADER).filter(|&b| b <= blob.len()).ok_or_else(len_err)?;
            let end = body.checked_add(u32_at(at + 4) as usize).ok_or_else(len_err)?;
            Ok((u32_at(at), body..end))
        };
        let mut at = chunks_end;
        let mut entity_section = None;
        if version >= VERSION_ENTITIES {
            let (count, frame) = section(at)?;
            if count > MAX_ZONE_ENTITIES {
                return err("too many entities");
            }
            at = frame.end;
            entity_section = Some((count, frame));
        }
        let mut light_section = None;
        if version >= VERSION_LIGHT {
            let (count, frame) = section(at)?;
            if count > MAX_CHUNKS {
                return err("too many lit chunks");
            }
            at = frame.end;
            light_section = Some((count, frame));
        }
        if at != blob.len() {
            return Err(len_err());
        }
        // checked, not wrapping: a crafted key near i32::MAX must not overflow on wasm32 either
        let base = |v: i32| v.checked_mul(ZONE_CHUNKS).ok_or_else(|| Error("a zone key out of range".into()));
        let (bx, bz) = (base(key.x)?, base(key.z)?);
        let data = unzstd(&blob[HEADER..chunks_end], MAX_DATA)?;
        let mut pos = 0;
        let mut chunks = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let x = read_varint(&data, &mut pos)? as i32;
            let z = read_varint(&data, &mut pos)? as i32;
            let y = unzigzag(read_varint(&data, &mut pos)?);
            let v = read_varint(&data, &mut pos)?;
            let n = read_varint(&data, &mut pos)? as usize;
            if !(0..ZONE_CHUNKS).contains(&x) || !(0..ZONE_CHUNKS).contains(&z) {
                return err("a chunk outside its zone");
            }
            if n > data.len() - pos {
                return err("a chunk runs past the end");
            }
            let k = ChunkKey([bx + x, y, bz + z]);
            let bytes = data[pos..pos + n].to_vec();
            // check it decodes (bounds, lengths) before anyone relies on it
            Chunk::decode(&bytes, v).map_err(Error)?;
            pos += n;
            chunks.push((k, v, bytes));
        }
        if pos != data.len() {
            return err("extra bytes after the chunks");
        }
        let entities = match entity_section {
            Some((count, frame)) => parse_entities(&blob[frame], count)?,
            None => Vec::new(),
        };
        let light = match light_section {
            Some((count, frame)) => {
                let held: BTreeSet<ChunkKey> = chunks.iter().map(|(k, _, _)| *k).collect();
                Some(parse_light(&blob[frame], count, [bx, bz], &held)?)
            }
            None => None,
        };
        Ok(Zone { key, palette_version, chunks, entities, light, version })
    }
}

/// Decodes a version 3 light section (its zstd frame): each record is a chunk the zone holds,
/// listed once, with its light checked by vox-core's decoder. The count is checked against the
/// section's size before anything is allocated, and nothing may follow the last record.
fn parse_light(src: &[u8], count: u32, base: [i32; 2], held: &BTreeSet<ChunkKey>) -> Result<Vec<(ChunkKey, Vec<u8>)>, Error> {
    let data = unzstd(src, MAX_LIGHT_DATA)?;
    let n = count as usize;
    if n.saturating_mul(LIGHT_RECORD_MIN) > data.len() {
        return err("more lit chunks than the section holds");
    }
    let at = |b: i32, v: i32| b.checked_add(v).ok_or_else(|| Error("a zone key out of range".into()));
    let mut pos = 0;
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let x = read_varint(&data, &mut pos)? as i32;
        let z = read_varint(&data, &mut pos)? as i32;
        let y = unzigzag(read_varint(&data, &mut pos)?);
        let len = read_varint(&data, &mut pos)? as usize;
        if !(0..ZONE_CHUNKS).contains(&x) || !(0..ZONE_CHUNKS).contains(&z) {
            return err("a lit chunk outside its zone");
        }
        let k = ChunkKey([at(base[0], x)?, y, at(base[1], z)?]);
        if !held.contains(&k) {
            return err(format!("light for chunk {:?}, which the zone doesn't hold", k.0));
        }
        if !seen.insert(k) {
            return err(format!("chunk {:?} is listed twice in the light", k.0));
        }
        let end = pos.checked_add(len).filter(|&e| e <= data.len()).ok_or_else(|| Error("a chunk's light runs past the end".into()))?;
        let bytes = &data[pos..end];
        // checked here so a bad light is refused on read; kept as bytes, as the chunks are
        ChunkLight::decode(bytes).map_err(|e| Error(format!("chunk {:?}'s light: {e}", k.0)))?;
        out.push((k, bytes.to_vec()));
        pos = end;
    }
    if pos != data.len() {
        return err("extra bytes after the light");
    }
    Ok(out)
}

/// Decodes a version 2 entity section (its zstd frame), checking every record before the
/// next is read. A name must be a component this build knows, its version must be the one
/// this build reads, and its value must pass [`Component::validate`] and re-encode to the
/// same bytes (so one entity has one blob).
fn parse_entities(src: &[u8], count: u32) -> Result<Vec<(EntityId, Component)>, Error> {
    let data = unzstd(src, MAX_ENTITY_DATA)?;
    let n = count as usize;
    if n.saturating_mul(RECORD_MIN) > data.len() {
        return err("more entities than the section holds");
    }
    let mut pos = 0;
    let mut ids = BTreeSet::new();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let id = u32::from_le_bytes(take_array(&data, &mut pos)?);
        let name_len = u16::from_le_bytes(take_array(&data, &mut pos)?) as usize;
        if name_len > MAX_ENTITY_NAME {
            return err("an entity's name is too long");
        }
        let name = std::str::from_utf8(take(&data, &mut pos, name_len)?).map_err(|_| Error("an entity's name isn't text".into()))?;
        let version = u16::from_le_bytes(take_array(&data, &mut pos)?);
        let len = u32::from_le_bytes(take_array(&data, &mut pos)?) as usize;
        if len > MAX_ENTITY_BYTES {
            return err(format!("entity {id} is too big"));
        }
        let payload = take(&data, &mut pos, len)?;
        let c: Component = wire::decode(payload).map_err(|e| Error(format!("entity {id}: {e}")))?;
        if c.name() != name {
            return err(format!("entity {id}: {name:?} isn't a component this build knows"));
        }
        if c.version() != version {
            return err(format!("entity {id}: {name} version {version}, this build reads {}", c.version()));
        }
        c.validate().map_err(|e| Error(format!("entity {id}: {e}")))?;
        if wire::encode(&c) != payload {
            return err(format!("entity {id}: its data isn't in canonical form"));
        }
        if !ids.insert(id) {
            return err(format!("entity {id} is listed twice"));
        }
        out.push((EntityId(id), c));
    }
    if pos != data.len() {
        return err("extra bytes after the entities");
    }
    Ok(out)
}

/// The next `n` bytes, advancing the position; refused (not panicked) past the end.
fn take<'a>(b: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8], Error> {
    let end = pos.checked_add(n).filter(|&e| e <= b.len()).ok_or_else(|| Error("an entity runs past the end".into()))?;
    let s = &b[*pos..end];
    *pos = end;
    Ok(s)
}

fn take_array<const N: usize>(b: &[u8], pos: &mut usize) -> Result<[u8; N], Error> {
    take(b, pos, N)?.try_into().map_err(|_| Error("an entity runs past the end".into()))
}

/// Decompress a zstd frame (pure Rust, so the browser can too), refusing more than `cap` bytes.
pub fn unzstd(src: &[u8], cap: usize) -> Result<Vec<u8>, Error> {
    use std::io::Read;
    let mut dec = ruzstd::decoding::StreamingDecoder::new(src).map_err(|e| Error(format!("zstd: {e}")))?;
    let mut out = Vec::new();
    let read = (&mut dec).take(cap as u64 + 1).read_to_end(&mut out).map_err(|e| Error(format!("zstd: {e}")))?;
    if read > cap {
        return err("decompresses to too much");
    }
    Ok(out)
}

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

fn unzigzag(v: u32) -> i32 {
    ((v >> 1) as i32) ^ -((v & 1) as i32)
}

fn varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varint(b: &[u8], pos: &mut usize) -> Result<u32, Error> {
    let mut v: u32 = 0;
    for shift in (0..35).step_by(7) {
        let Some(&byte) = b.get(*pos) else { return err("truncated") };
        *pos += 1;
        v |= ((byte & 0x7f) as u32).checked_shl(shift).unwrap_or(0);
        if byte & 0x80 == 0 {
            return Ok(v);
        }
    }
    err("a number too long")
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{
        World,
        entity::{Axis, Dest, Objective, Portal, Settings, Spawn},
        world::Bounds,
    };

    fn world() -> World {
        let mut w = World::new(Bounds { lo: [-600, -64, -600], hi: [600, 128, 600] }, 9);
        let mut s = 7u32;
        for _ in 0..20000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let c = [(s % 900) as i32 - 450, ((s >> 9) % 100) as i32 - 40, ((s >> 18) % 900) as i32 - 450];
            w.set(c, (s % 9) as u16 + 1);
        }
        w
    }

    fn zones(w: &World) -> std::collections::BTreeMap<ZoneKey, Vec<ChunkKey>> {
        let mut m: std::collections::BTreeMap<ZoneKey, Vec<ChunkKey>> = Default::default();
        for k in w.keys() {
            m.entry(zone_of(k)).or_default().push(k);
        }
        m
    }

    /// One zone of the test world, with chunks and no entities.
    fn a_zone() -> Zone {
        let w = world();
        let (key, ks) = zones(&w).into_iter().next().unwrap();
        Zone::from_chunks(key, 1, ks.iter().map(|k| (*k, w.chunk(*k).unwrap())))
    }

    fn entities() -> Vec<(EntityId, Component)> {
        vec![
            (EntityId(9), Component::Settings(Settings { json: r#"{"sky":"earth","time":16.5}"#.into() })),
            (
                EntityId(2),
                Component::Portal(Portal {
                    name: "void".into(),
                    at: [0.0, 0.0, 11.5],
                    axis: Axis::Z,
                    size: [8.0, 16.0],
                    yaw: 0.0,
                    level: "void".into(),
                    to: Dest::World { world: "yard".into() },
                    key: Some(7),
                }),
            ),
            (EntityId(5), Component::Objective(Objective { name: "the altar".into(), at: [0.0, 0.0, -9.0], radius: 3.0 })),
            (EntityId(7), Component::Spawn(Spawn { at: [1.0, 2.0, 3.0], yaw: 90.0 })),
        ]
    }

    /// A version 1 blob written by the encoder before entities existed (a six-block test zone,
    /// palette 3), with the hash it had then.
    const V1_FIXTURE: &[u8] = &[
        0x56, 0x4f, 0x58, 0x52, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00,
        0x23, 0x00, 0x00, 0x00, 0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x1a, 0xd1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x15, 0x40, 0x00,
        0x01, 0x01, 0x01, 0x02, 0x01, 0x03, 0x01, 0x04, 0x01, 0x05, 0x9e, 0x48, 0x00, 0x01, 0x02, 0x9c, 0xb7, 0x01, 0x00,
    ];
    const V1_HASH: &str = "2e34dd26017d5022d13a0d1276e0d3f7";

    #[test]
    fn zones_round_trip_with_the_same_blocks() {
        let w = world();
        for (key, ks) in zones(&w) {
            let r = Zone::from_chunks(key, 3, ks.iter().map(|k| (*k, w.chunk(*k).unwrap())));
            let (blob, hash) = r.encode().unwrap();
            let back = Zone::decode(&blob).unwrap();
            assert_eq!(back.key, key);
            assert_eq!(back.palette_version, 3);
            assert_eq!(back.hash().unwrap(), hash, "the hash survives the trip");
            for (k, c) in back.decode_chunks().unwrap() {
                let orig = w.chunk(k).unwrap();
                assert_eq!(c.encode(), orig.encode(), "{k:?}");
                assert_eq!(c.version, orig.version);
            }
        }
    }

    #[test]
    fn negative_zones_and_heights_work() {
        assert_eq!(zone_of(ChunkKey([-1, 0, -17])), ZoneKey { x: -1, z: -2 });
        assert_eq!(zone_of(ChunkKey([16, -3, 15])), ZoneKey { x: 1, z: 0 });
        for v in [0, 1, -1, 1000, -1000, i32::MAX, i32::MIN] {
            assert_eq!(unzigzag(zigzag(v)), v);
        }
    }

    #[test]
    fn the_hash_ignores_order_and_compression_but_not_content() {
        let w = world();
        let (key, ks) = zones(&w).into_iter().next().unwrap();
        let a = Zone::from_chunks(key, 1, ks.iter().map(|k| (*k, w.chunk(*k).unwrap())));
        let b = Zone::from_chunks(key, 1, ks.iter().rev().map(|k| (*k, w.chunk(*k).unwrap())));
        assert_eq!(a.hash().unwrap(), b.hash().unwrap());
        let mut c = a.clone();
        c.chunks[0].1 += 1;
        assert_ne!(a.hash().unwrap(), c.hash().unwrap());
    }

    #[test]
    fn crafted_blobs_are_refused_not_crashed_on() {
        let w = world();
        let (key, ks) = zones(&w).into_iter().next().unwrap();
        let (good, _) = Zone::from_chunks(key, 1, ks.iter().map(|k| (*k, w.chunk(*k).unwrap()))).encode().unwrap();
        for n in 0..good.len().min(4000) {
            let _ = Zone::decode(&good[..n]);
        }
        let mut wrong_count = good.clone();
        wrong_count[16..20].copy_from_slice(&(MAX_CHUNKS + 1).to_le_bytes());
        assert!(Zone::decode(&wrong_count).is_err());
        let mut flipped = good.clone();
        let mid = HEADER + (good.len() - HEADER) / 2;
        flipped[mid] ^= 0x55;
        let _ = Zone::decode(&flipped);
        // a frame that would decompress to more than allowed
        let bomb = zstd::bulk::compress(&vec![0u8; 1 << 20], 19).unwrap();
        assert!(unzstd(&bomb, 1000).is_err());
        assert!(Zone::decode(b"VOXR").is_err());
        let mut far = good.clone();
        far[6..10].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(Zone::decode(&far).is_err(), "a key that overflows is refused");
        assert!(Zone::decode(b"nope").is_err());
    }

    #[test]
    fn a_version_1_blob_reads_with_no_entities_and_keeps_its_hash() {
        let z = Zone::decode(V1_FIXTURE).unwrap();
        assert_eq!(z.version, VERSION_CHUNKS_ONLY);
        assert!(z.entities.is_empty());
        assert!(z.light.is_none(), "a version 1 zone has no light");
        assert!(!z.chunks.is_empty());
        assert_eq!(z.hash().unwrap().hex(), V1_HASH);
        let (blob, hash) = z.encode().unwrap();
        assert_eq!(blob, V1_FIXTURE, "written back as version 1, byte for byte");
        assert_eq!(hash.hex(), V1_HASH);
    }

    #[test]
    fn a_version_1_zone_cannot_hold_entities() {
        let mut z = Zone::decode(V1_FIXTURE).unwrap();
        z.entities = entities();
        assert!(z.encode().is_err());
        assert!(z.hash().is_err());
    }

    #[test]
    fn version_2_round_trips_portal_settings_objective_and_spawn() {
        let mut z = a_zone();
        z.version = VERSION_ENTITIES;
        z.light = None;
        z.entities = entities();
        let (blob, hash) = z.encode().unwrap();
        let back = Zone::decode(&blob).unwrap();
        assert_eq!(back.version, VERSION_ENTITIES);
        assert!(back.light.is_none(), "a version 2 zone has no light");
        let mut want = entities();
        want.sort_by_key(|(id, _)| id.0);
        assert_eq!(back.entities, want);
        assert_eq!(back.hash().unwrap(), hash, "the hash survives the trip");
        assert_eq!(back.chunks.len(), z.chunks.len());
    }

    #[test]
    fn the_largest_entity_section_encodes_and_decodes() {
        // the most a zone may hold: MAX_ZONE_ENTITIES settings of the largest size each. Its
        // uncompressed section must be under the decode cap, or the zone could be written and
        // never read back.
        let json = format!(r#"{{"x":"{}"}}"#, "a".repeat(vox_core::entity::MAX_SETTINGS - 8));
        let mut z = Zone::from_chunks(ZoneKey { x: 0, z: 0 }, 1, std::iter::empty());
        z.entities = (1..=MAX_ZONE_ENTITIES).map(|id| (EntityId(id), Component::Settings(Settings { json: json.clone() }))).collect();
        let (blob, hash) = z.encode().unwrap();
        let back = Zone::decode(&blob).unwrap();
        assert_eq!(back.entities.len(), MAX_ZONE_ENTITIES as usize);
        assert_eq!(back.hash().unwrap(), hash);
        // the caps keep the section under the cap, so the encoder's own refusal is a backstop
        assert!(z.entity_data().unwrap().len() <= MAX_ENTITY_DATA);
    }

    #[test]
    fn changing_an_entity_changes_the_hash() {
        let mut a = a_zone();
        a.entities = entities();
        let before = a.hash().unwrap();
        let mut b = a.clone();
        if let Component::Objective(o) = &mut b.entities[2].1 {
            o.radius = 4.0;
        }
        assert_ne!(before, b.hash().unwrap());
        let mut c = a.clone();
        c.entities.pop();
        assert_ne!(before, c.hash().unwrap());
        let mut d = a.clone();
        d.entities.reverse();
        assert_eq!(before, d.hash().unwrap(), "order does not matter");
    }

    /// A version 2 zone with no chunks and the given raw entity section.
    fn zone_with_section(count: u32, raw: &[u8]) -> Vec<u8> {
        let no_chunks = zstd::bulk::compress(&[], 9).unwrap();
        let packed = zstd::bulk::compress(raw, 9).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION_ENTITIES.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(no_chunks.len() as u32).to_le_bytes());
        out.extend_from_slice(&no_chunks);
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&packed);
        out
    }

    fn record(id: u32, name: &[u8], version: u16, payload: &[u8]) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend_from_slice(&id.to_le_bytes());
        r.extend_from_slice(&(name.len() as u16).to_le_bytes());
        r.extend_from_slice(name);
        r.extend_from_slice(&version.to_le_bytes());
        r.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        r.extend_from_slice(payload);
        r
    }

    fn spawn_payload() -> Vec<u8> {
        wire::encode(&Component::Spawn(Spawn { at: [1.0, 2.0, 3.0], yaw: 90.0 }))
    }

    #[test]
    fn a_hand_built_entity_section_is_read_when_it_is_valid() {
        let blob = zone_with_section(1, &record(1, b"vox::Spawn", 1, &spawn_payload()));
        let z = Zone::decode(&blob).unwrap();
        assert_eq!(z.entities, vec![(EntityId(1), Component::Spawn(Spawn { at: [1.0, 2.0, 3.0], yaw: 90.0 }))]);
    }

    #[test]
    fn crafted_entity_sections_are_refused_not_crashed_on() {
        // a count over the cap, with nothing after it: refused before anything is allocated
        assert!(Zone::decode(&zone_with_section(MAX_ZONE_ENTITIES + 1, &[])).is_err());
        // a count the section cannot hold
        assert!(Zone::decode(&zone_with_section(2, &record(1, b"vox::Spawn", 1, &spawn_payload()))).is_err());
        // a record whose length runs past the end (the length field sits after id, name and version)
        let mut past = record(1, b"vox::Spawn", 1, &[1, 2, 3]);
        past[18..22].copy_from_slice(&1000u32.to_le_bytes());
        assert!(Zone::decode(&zone_with_section(1, &past)).is_err());
        // a name that is not a component this build knows
        assert!(Zone::decode(&zone_with_section(1, &record(1, b"vox::Nope", 1, &spawn_payload()))).is_err());
        // a payload that is not postcard for its component
        assert!(Zone::decode(&zone_with_section(1, &record(1, b"vox::Spawn", 1, &[0xff]))).is_err());
        // a value that fails validate (a non-finite yaw)
        let nan = wire::encode(&Component::Spawn(Spawn { at: [0.0; 3], yaw: f32::NAN }));
        assert!(Zone::decode(&zone_with_section(1, &record(1, b"vox::Spawn", 1, &nan))).is_err());
        // a version this build does not know
        assert!(Zone::decode(&zone_with_section(1, &record(1, b"vox::Spawn", 2, &spawn_payload()))).is_err());
        // a payload over the byte cap
        let huge = vec![0u8; MAX_ENTITY_BYTES + 1];
        assert!(Zone::decode(&zone_with_section(1, &record(1, b"vox::Spawn", 1, &huge))).is_err());
        // a name over the cap
        let long = vec![b'a'; MAX_ENTITY_NAME + 1];
        assert!(Zone::decode(&zone_with_section(1, &record(1, &long, 1, &spawn_payload()))).is_err());
        // the same id twice
        let twice = [record(1, b"vox::Spawn", 1, &spawn_payload()), record(1, b"vox::Spawn", 1, &spawn_payload())].concat();
        assert!(Zone::decode(&zone_with_section(2, &twice)).is_err());
        // bytes after the last record
        let mut trailing = record(1, b"vox::Spawn", 1, &spawn_payload());
        trailing.push(0);
        assert!(Zone::decode(&zone_with_section(1, &trailing)).is_err());
        // bytes after the entity section
        let mut good = a_zone();
        good.version = VERSION_ENTITIES;
        good.light = None;
        good.entities = entities();
        let (blob, _) = good.encode().unwrap();
        let mut junk = blob.clone();
        junk.push(0);
        assert!(Zone::decode(&junk).is_err());
        for n in 0..blob.len().min(4000) {
            let _ = Zone::decode(&blob[..n]);
        }
    }

    /// A version 3 zone of the test world's first zone, with light on its first two chunks: one
    /// uniform, one dense with a different value in every cell.
    fn lit_zone() -> Zone {
        let mut z = a_zone();
        let mut dense = ChunkLight::uniform(15, 0);
        for idx in 0..32_768u16 {
            dense.set(idx, ((idx / 1024) % 16) as u8, (idx % 16) as u8);
        }
        let (first, second) = (z.chunks[0].0, z.chunks[1].0);
        z.light = Some(vec![(first, ChunkLight::uniform(15, 0).encode()), (second, dense.encode())]);
        z
    }

    /// One light record as the layout has it: the chunk's x, z and y, then the light's length
    /// and bytes.
    fn light_record(out: &mut Vec<u8>, k: ChunkKey, bytes: &[u8]) {
        varint(out, k.0[0].rem_euclid(ZONE_CHUNKS) as u32);
        varint(out, k.0[2].rem_euclid(ZONE_CHUNKS) as u32);
        varint(out, zigzag(k.0[1]));
        varint(out, bytes.len() as u32);
        out.extend_from_slice(bytes);
    }

    /// `blob` (a version 3 zone) with its light section replaced by `count` and the raw light
    /// records, compressed and sized to match, so only the count or the records can be wrong.
    fn with_light_section(blob: &[u8], count: u32, raw: &[u8]) -> Vec<u8> {
        let u32_at = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap()) as usize;
        let chunks_end = HEADER + u32_at(20);
        let light_at = chunks_end + SECTION_HEADER + u32_at(chunks_end + 4);
        let packed = zstd::bulk::compress(raw, 9).unwrap();
        let mut out = blob[..light_at].to_vec();
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&packed);
        out
    }

    #[test]
    fn version_3_round_trips_light_with_the_chunks() {
        let z = lit_zone();
        let (blob, hash) = z.encode().unwrap();
        let back = Zone::decode(&blob).unwrap();
        assert_eq!(back.version, FORMAT_VERSION);
        let mut want = z.light.clone().unwrap();
        want.sort_by_key(|(k, _)| (k.0[1], k.0[2], k.0[0]));
        assert_eq!(back.light.as_ref().unwrap(), &want);
        let decoded = back.decode_light().unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].1, ChunkLight::uniform(15, 0));
        assert_eq!(decoded[1].1.get(1500), (1, 12), "a dense chunk decodes cell by cell: 1500 is y 1, cell 12");
        assert_eq!(back.hash().unwrap(), hash, "the hash survives the trip");
        assert_eq!(back.encode().unwrap().0, blob, "written back byte for byte");
    }

    #[test]
    fn a_version_3_zone_with_no_light_round_trips_as_an_empty_list() {
        let z = a_zone();
        assert_eq!(z.light, Some(Vec::new()));
        let back = Zone::decode(&z.encode().unwrap().0).unwrap();
        assert_eq!(back.light, Some(Vec::new()));
    }

    #[test]
    fn changing_a_light_value_changes_the_hash() {
        let a = lit_zone();
        let before = a.hash().unwrap();
        let mut b = a.clone();
        b.light.as_mut().unwrap()[0].1 = ChunkLight::uniform(3, 4).encode();
        assert_ne!(before, b.hash().unwrap());
    }

    #[test]
    fn a_version_2_hash_is_unchanged_by_version_3() {
        // pinned from the version 2 code before light existed: a version 2 zone's hash must not move
        const V2_HASH: &str = "319514f1b9ec1484c116475497f7cba0";
        let mut z = a_zone();
        z.version = VERSION_ENTITIES;
        z.light = None;
        z.entities = entities();
        assert_eq!(z.hash().unwrap().hex(), V2_HASH);
        let (blob, hash) = z.encode().unwrap();
        assert_eq!(hash.hex(), V2_HASH);
        let back = Zone::decode(&blob).unwrap();
        assert!(back.light.is_none());
        assert_eq!(back.hash().unwrap().hex(), V2_HASH);
        assert_eq!(back.encode().unwrap().0, blob, "written back as version 2, byte for byte");
    }

    #[test]
    fn light_must_match_the_format_version() {
        let mut v2 = lit_zone();
        v2.version = VERSION_ENTITIES;
        assert!(v2.encode().is_err(), "a version 2 zone can't hold light");
        let mut v3 = lit_zone();
        v3.light = None;
        assert!(v3.encode().is_err(), "a version 3 zone must say what its light is");
        assert!(v3.hash().is_err());
    }

    #[test]
    fn light_for_a_chunk_the_zone_does_not_hold_is_refused() {
        // a chunk in this zone's columns, at a height the zone holds none
        let k = zone_of(lit_zone().chunks[0].0);
        let stray = ChunkKey([k.x * ZONE_CHUNKS, 1000, k.z * ZONE_CHUNKS]);
        let mut z = lit_zone();
        z.light.as_mut().unwrap().push((stray, ChunkLight::uniform(15, 0).encode()));
        assert!(z.encode().is_err(), "refused on write");
        assert!(z.hash().is_err());
        // and on read: the same record, hand-added to a good section
        let good = lit_zone();
        let (blob, _) = good.encode().unwrap();
        let mut raw = good.light_data().unwrap();
        light_record(&mut raw, stray, &ChunkLight::uniform(15, 0).encode());
        let n = good.light.as_ref().unwrap().len() as u32;
        assert!(Zone::decode(&with_light_section(&blob, n, &good.light_data().unwrap())).is_ok());
        assert!(Zone::decode(&with_light_section(&blob, n + 1, &raw)).is_err());
    }

    #[test]
    fn a_light_section_whose_count_does_not_match_is_refused() {
        let good = lit_zone();
        let (blob, _) = good.encode().unwrap();
        let raw = good.light_data().unwrap();
        let n = good.light.as_ref().unwrap().len() as u32;
        assert!(Zone::decode(&with_light_section(&blob, n, &raw)).is_ok(), "the same records, counted right, read");
        assert!(Zone::decode(&with_light_section(&blob, n + 1, &raw)).is_err(), "one more than there are");
        assert!(Zone::decode(&with_light_section(&blob, n - 1, &raw)).is_err(), "one fewer: bytes are left over");
        assert!(Zone::decode(&with_light_section(&blob, 0, &raw)).is_err(), "none counted");
        assert!(Zone::decode(&with_light_section(&blob, MAX_CHUNKS + 1, &raw)).is_err(), "over the chunk cap");
        // a count the section cannot hold is refused before anything is allocated for it
        assert!(Zone::decode(&with_light_section(&blob, 1 << 30, &[])).is_err());
    }

    #[test]
    fn a_truncated_light_section_is_refused() {
        let good = lit_zone();
        let (blob, _) = good.encode().unwrap();
        for cut in 1..=12 {
            assert!(Zone::decode(&blob[..blob.len() - cut]).is_err(), "cut {cut} bytes from the end");
        }
        // a frame cut short with its header made to match: the last record runs past the end
        let raw = good.light_data().unwrap();
        let n = good.light.as_ref().unwrap().len() as u32;
        assert!(Zone::decode(&with_light_section(&blob, n, &raw[..raw.len() - 1])).is_err());
    }

    #[test]
    fn a_version_2_blob_has_no_light_section_to_read() {
        // a version 2 blob with a light section's bytes after its entities is a length error
        let mut z = a_zone();
        z.version = VERSION_ENTITIES;
        z.light = None;
        z.entities = entities();
        let (mut blob, _) = z.encode().unwrap();
        blob.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(Zone::decode(&blob).is_err());
    }

    #[test]
    fn a_light_blob_that_is_not_light_is_refused_on_write_and_on_read() {
        // a run that covers no cells: not a light vox-core decodes
        let bad = vec![0u8, 1];
        let mut z = lit_zone();
        let k = z.chunks[0].0;
        z.light.as_mut().unwrap()[0].1 = bad.clone();
        assert!(z.encode().is_err());
        let good = lit_zone();
        let (blob, _) = good.encode().unwrap();
        let mut raw = Vec::new();
        light_record(&mut raw, k, &bad);
        assert!(Zone::decode(&with_light_section(&blob, 1, &raw)).is_err());
    }
}
