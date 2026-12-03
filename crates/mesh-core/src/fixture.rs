//! Deterministic fixture mesh: a seeded organic blob written as GLB.
//!
//! No model is involved. The fixture exercises the generate → cleanup →
//! preview chain on any CPU, so CI needs no GPU and no network.

use serde_json::{json, Value};

/// FNV-1a 64-bit hash, used to derive seeds from inputs.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct SplitMix(u64);

impl SplitMix {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn icosphere(subdivisions: u8) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut verts: Vec<[f64; 3]> = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ]
    .iter()
    .map(|v| normalize(*v))
    .collect();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..subdivisions {
        let mut cache = std::collections::HashMap::new();
        let mut next = Vec::with_capacity(faces.len() * 4);
        let mut mid = |a: u32, b: u32, verts: &mut Vec<[f64; 3]>| -> u32 {
            let key = (a.min(b), a.max(b));
            *cache.entry(key).or_insert_with(|| {
                let (pa, pb) = (verts[a as usize], verts[b as usize]);
                verts.push(normalize([
                    (pa[0] + pb[0]) / 2.0,
                    (pa[1] + pb[1]) / 2.0,
                    (pa[2] + pb[2]) / 2.0,
                ]));
                (verts.len() - 1) as u32
            })
        };
        for [a, b, c] in faces {
            let ab = mid(a, b, &mut verts);
            let bc = mid(b, c, &mut verts);
            let ca = mid(c, a, &mut verts);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        faces = next;
    }
    (verts, faces)
}

fn pad4(bytes: &mut Vec<u8>, fill: u8) {
    while bytes.len() % 4 != 0 {
        bytes.push(fill);
    }
}

/// Synthesises a seeded organic blob as a binary glTF (GLB).
///
/// `subdivisions` is clamped to 0..=5 (20 · 4ⁿ triangles; 5 → 20 480).
pub fn fixture_glb(seed: u64, subdivisions: u8) -> Vec<u8> {
    let (sphere, faces) = icosphere(subdivisions.min(5));
    let mut rng = SplitMix(seed);
    let lobes: Vec<([f64; 3], f64, f64)> = (0..5)
        .map(|_| {
            let dir = normalize([
                rng.next_f64() * 2.0 - 1.0,
                rng.next_f64() * 2.0 - 1.0,
                rng.next_f64() * 2.0 - 1.0,
            ]);
            (
                dir,
                0.15 + rng.next_f64() * 0.35,
                2.0 + rng.next_f64() * 6.0,
            )
        })
        .collect();
    let stretch = [
        0.7 + rng.next_f64() * 0.6,
        0.9 + rng.next_f64() * 0.8,
        0.6 + rng.next_f64() * 0.5,
    ];
    let positions: Vec<[f64; 3]> = sphere
        .iter()
        .map(|v| {
            let mut r = 1.0;
            for (dir, amp, sharp) in &lobes {
                let d = v[0] * dir[0] + v[1] * dir[1] + v[2] * dir[2];
                r += amp * d.max(0.0).powf(*sharp);
            }
            [
                v[0] * r * stretch[0] * 0.25,
                v[1] * r * stretch[1] * 0.25 + 0.3,
                v[2] * r * stretch[2] * 0.25,
            ]
        })
        .collect();
    let mut normals = vec![[0.0f64; 3]; positions.len()];
    for [a, b, c] in &faces {
        let (pa, pb, pc) = (
            positions[*a as usize],
            positions[*b as usize],
            positions[*c as usize],
        );
        let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let w = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        for idx in [a, b, c] {
            let slot = &mut normals[*idx as usize];
            slot[0] += n[0];
            slot[1] += n[1];
            slot[2] += n[2];
        }
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut bin: Vec<u8> = Vec::new();
    for p in &positions {
        for axis in 0..3 {
            let value = p[axis] as f32;
            lo[axis] = lo[axis].min(f64::from(value));
            hi[axis] = hi[axis].max(f64::from(value));
            bin.extend_from_slice(&value.to_le_bytes());
        }
    }
    let normal_offset = bin.len();
    for n in &normals {
        for value in normalize(*n) {
            bin.extend_from_slice(&(value as f32).to_le_bytes());
        }
    }
    let index_offset = bin.len();
    for face in &faces {
        for index in face {
            bin.extend_from_slice(&index.to_le_bytes());
        }
    }
    let count = positions.len();
    let gltf = json!({
        "asset": {"version": "2.0", "generator": "daimon-mesh fixture"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "fixture", "mesh": 0}],
        "meshes": [{"name": "fixture", "primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0
        }]}],
        "materials": [{"name": "fixture_clay", "pbrMetallicRoughness": {
            "baseColorFactor": [0.72, 0.55, 0.42, 1.0], "metallicFactor": 0.0,
            "roughnessFactor": 0.7
        }}],
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": normal_offset, "target": 34962},
            {"buffer": 0, "byteOffset": normal_offset,
             "byteLength": index_offset - normal_offset, "target": 34962},
            {"buffer": 0, "byteOffset": index_offset,
             "byteLength": bin.len() - index_offset, "target": 34963}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3",
             "min": lo, "max": hi},
            {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5125, "count": faces.len() * 3, "type": "SCALAR"}
        ]
    });
    let mut json_bytes = gltf.to_string().into_bytes();
    pad4(&mut json_bytes, b' ');
    pad4(&mut bin, 0);
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

/// Parses the JSON chunk of a GLB, checking the header and lengths.
pub fn glb_json_chunk(bytes: &[u8]) -> Option<Value> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return None;
    }
    let word = |at: usize| -> Option<usize> {
        let slice: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(slice)).ok()
    };
    if word(4)? != 2 || word(8)? != bytes.len() {
        return None;
    }
    let json_len = word(12)?;
    if bytes.get(16..20)? != b"JSON" {
        return None;
    }
    serde_json::from_slice(bytes.get(20..20 + json_len)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_is_valid_and_deterministic() {
        let a = fixture_glb(7, 3);
        let b = fixture_glb(7, 3);
        let c = fixture_glb(8, 3);
        assert_eq!(a, b);
        assert_ne!(a, c);
        let json = glb_json_chunk(&a).expect("valid GLB");
        assert_eq!(json["asset"]["version"], json!("2.0"));
        assert_eq!(json["accessors"][2]["count"], json!(20 * 64 * 3));
        assert_eq!(a.len() % 4, 0);
    }

    #[test]
    fn subdivisions_are_clamped() {
        let json = glb_json_chunk(&fixture_glb(1, 9)).expect("valid GLB");
        assert_eq!(json["accessors"][2]["count"], json!(20 * 1024 * 3));
    }

    #[test]
    fn rejects_non_glb() {
        assert!(glb_json_chunk(b"not a glb at all, sorry").is_none());
    }

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a64(b"a"), fnv1a64(b"b"));
    }
}
