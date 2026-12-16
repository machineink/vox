//! `GET /w/<id>/preview.png?step=N`: a top-down picture of a generated world, for the editor page
//! (docs/design/world-generators.md, "Generator preview as built"). The world is made as a server
//! would make it (`Level::preview_ppm`), with the templates editors have saved since the host
//! started, so a template just saved shows in the next picture. Only the world's own seed is
//! drawn: no player, no saved edit, nothing private, so the route is as public as the world's
//! name. One picture is made at a time, because making one is the whole generator run.

use std::io::Write;

use axum::{
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use tokio::sync::Semaphore;

use super::Host;

/// Pictures being made now: one, so a page asking in a loop cannot hold every core.
static BUSY: Semaphore = Semaphore::const_new(1);

#[derive(Deserialize)]
pub(super) struct Ask {
    step: Option<i32>,
}

pub(super) async fn picture(
    State(host): State<Host>,
    Path(name): Path<String>,
    Query(ask): Query<Ask>,
) -> Response {
    let Some(world) = host.world(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // an instance is a copy a party holds; a picture of its template is the template's own route
    let (None, Some(level)) = (world.ends, world.cfg.seed_world.clone()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !level.is_generated() {
        return (StatusCode::NOT_FOUND, "that world has no generator to draw").into_response();
    }
    let mut pools = world.cfg.pools.clone();
    if let Some(dir) = world.cfg.templates_out.clone() {
        let saved = tokio::task::spawn_blocking(move || vox_format::template::load_pools(&dir))
            .await
            .unwrap_or_default();
        pools = pools.merged(&saved);
    }
    let Ok(_turn) = BUSY.try_acquire() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "a picture is being made; try again",
        )
            .into_response();
    };
    // a coarser step for a bigger world keeps the picture a screen's size
    let step = ask.step.unwrap_or(4);
    let made = tokio::task::spawn_blocking(move || level.preview_ppm(&pools, step)).await;
    match made {
        Ok(Ok((ppm, [w, d]))) => match png(&ppm, w, d) {
            Some(bytes) => (
                [
                    (header::CONTENT_TYPE, "image/png"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                bytes,
            )
                .into_response(),
            None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Ok(Err(e)) => (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A PNG of the PPM's pixels (the header is skipped by length). Not compressed (stored deflate
/// blocks): a picture of a few hundred pixels across is some hundreds of kilobytes, local to the
/// host and the edge, and no compressor is another dependency.
fn png(ppm: &[u8], w: usize, d: usize) -> Option<Vec<u8>> {
    let pixels = ppm.get(ppm.len().checked_sub(w.checked_mul(d)?.checked_mul(3)?)?..)?;
    let mut raw = Vec::with_capacity(pixels.len() + d);
    for row in pixels.chunks(w * 3) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::new();
    head.extend_from_slice(&u32::try_from(w).ok()?.to_be_bytes());
    head.extend_from_slice(&u32::try_from(d).ok()?.to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bits, RGB
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.write_all(data).ok();
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_png_have_the_known_shape() {
        // the standard check value of CRC-32
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let ppm = [b"P6\n2 1\n255\n".as_slice(), &[255, 0, 0, 0, 255, 0]].concat();
        let p = png(&ppm, 2, 1).unwrap();
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[12..16], b"IHDR");
        assert!(p.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
        assert!(png(&ppm[..4], 2, 1).is_none(), "a short picture is refused");
    }
}
