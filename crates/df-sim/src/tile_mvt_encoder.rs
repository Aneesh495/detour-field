use serde::{Deserialize, Serialize};

use df_core::{BoundingBox, LatLon};

use crate::tiles::OfflineVectorTile;

/// Zigzag + varint encoded compact offline vector tile payload modeled on Mapbox MVT commands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncodedCompactTile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
    pub extent: u32,
    pub feature_count: usize,
    pub command_bytes: Vec<u8>,
    pub road_names: Vec<String>,
}

pub fn encode_offline_tile_commands(
    tile: &OfflineVectorTile,
    bbox: BoundingBox,
    extent: u32,
) -> EncodedCompactTile {
    let ext = extent.max(256) as f64;
    let lon_span = (bbox.max_lon - bbox.min_lon).max(1e-6);
    let lat_span = (bbox.max_lat - bbox.min_lat).max(1e-6);
    let mut command_bytes = Vec::new();
    let mut road_names = Vec::with_capacity(tile.roads.len());

    for road in &tile.roads {
        road_names.push(road.name.clone());
        if road.coords.len() < 2 {
            continue;
        }
        let mut cursor_x = 0i32;
        let mut cursor_y = 0i32;

        for (idx, &[lat, lon]) in road.coords.iter().enumerate() {
            let pt = LatLon { lat, lon };
            let gx = (((pt.lon - bbox.min_lon) / lon_span) * ext)
                .round()
                .clamp(0.0, ext) as i32;
            let gy = ((1.0 - (pt.lat - bbox.min_lat) / lat_span) * ext)
                .round()
                .clamp(0.0, ext) as i32;

            let cmd_id = if idx == 0 { 1u32 } else { 2u32 }; // 1 = MoveTo, 2 = LineTo
            if idx == 0 {
                write_varint_u32(&mut command_bytes, (1 << 3) | cmd_id);
            } else if idx == 1 {
                let line_cnt = (road.coords.len() - 1) as u32;
                write_varint_u32(&mut command_bytes, (line_cnt << 3) | cmd_id);
            }

            let dx = gx - cursor_x;
            let dy = gy - cursor_y;
            write_varint_u32(&mut command_bytes, zigzag_i32(dx));
            write_varint_u32(&mut command_bytes, zigzag_i32(dy));
            cursor_x = gx;
            cursor_y = gy;
        }
    }

    EncodedCompactTile {
        z: tile.z,
        x: tile.x,
        y: tile.y,
        extent: extent.max(256),
        feature_count: tile.roads.len(),
        command_bytes,
        road_names,
    }
}

#[inline]
fn zigzag_i32(n: i32) -> u32 {
    ((n << 1) ^ (n >> 31)) as u32
}

fn write_varint_u32(buf: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        buf.push((v as u8) | 0x80);
        v >>= 7;
    }
    buf.push(v as u8);
}
