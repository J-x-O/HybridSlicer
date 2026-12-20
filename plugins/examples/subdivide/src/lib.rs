//! Subdivide: splits each triangle into four at the middles of its edges. The shape stays the
//! same, and two triangles that shared an edge share its middle point, so a closed model stays
//! closed. An example of a `mesh-tool` plugin.
use hybridslicer_plugin::{mesh_tool_plugin, Mesh, Params};
use std::collections::HashMap;

mesh_tool_plugin!(manifest = "../manifest.json", run = run);

fn run(mut m: Mesh, p: &Params) -> Result<Mesh, String> {
    for _ in 0..p.int("times")?.clamp(1, 4) {
        if m.triangles.len() * 4 > 4_000_000 {
            return Err("the model would get more than 4 million triangles".into());
        }
        m = once(m);
    }
    Ok(m)
}

fn once(m: Mesh) -> Mesh {
    let mut vertices = m.vertices.clone();
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut middle = |a: u32, b: u32| -> u32 {
        *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let (p, q) = (m.vertices[a as usize], m.vertices[b as usize]);
            vertices.push([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5, (p[2] + q[2]) * 0.5]);
            vertices.len() as u32 - 1
        })
    };
    let mut triangles = Vec::with_capacity(m.triangles.len() * 4);
    for &[a, b, c] in &m.triangles {
        let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
        triangles.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
    }
    Mesh { vertices, triangles }
}
