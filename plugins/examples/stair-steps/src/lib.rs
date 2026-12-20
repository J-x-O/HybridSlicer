//! Stair steps: a block of steps that get lower towards the front. An example of a `generator`
//! plugin. The model is closed and every edge is shared by exactly two triangles: the sides are
//! cut into one square per step and layer, so their points meet the step tops, risers, back
//! and bottom exactly.
use hybridslicer_plugin::{generator_plugin, Mesh, Params};
use std::collections::HashMap;

generator_plugin!(manifest = "../manifest.json", run = run);

struct Builder {
    mesh: Mesh,
    at: HashMap<(u32, u32, u32), u32>,
    d: f32,
    h: f32,
    w: f32,
}

impl Builder {
    /// The point at step column `i`, height level `j`, on the front (`y` 0) or back (`y` 1).
    fn point(&mut self, i: u32, j: u32, y: u32) -> u32 {
        let (d, h, w) = (self.d, self.h, self.w);
        let mesh = &mut self.mesh;
        *self.at.entry((i, j, y)).or_insert_with(|| {
            mesh.vertices.push([i as f32 * d, y as f32 * w, j as f32 * h]);
            mesh.vertices.len() as u32 - 1
        })
    }

    /// Two triangles for four points given counter-clockwise from outside.
    fn quad(&mut self, q: [(u32, u32, u32); 4]) {
        let [a, b, c, d] = q.map(|(i, j, y)| self.point(i, j, y));
        self.mesh.triangles.push([a, b, c]);
        self.mesh.triangles.push([a, c, d]);
    }
}

fn run(p: &Params) -> Result<Mesh, String> {
    let n = p.int("steps")?.clamp(1, 50) as u32;
    let mut b = Builder { mesh: Mesh::default(), at: HashMap::new(), d: p.number("step_depth")? as f32, h: p.number("step_height")? as f32, w: p.number("width")? as f32 };
    // Column i (from the back) is n - i levels tall.
    for i in 0..n {
        let top = n - i;
        for j in 0..top {
            b.quad([(i, j, 0), (i + 1, j, 0), (i + 1, j + 1, 0), (i, j + 1, 0)]); // front side
            b.quad([(i, j, 1), (i, j + 1, 1), (i + 1, j + 1, 1), (i + 1, j, 1)]); // back side
        }
        b.quad([(i, top, 0), (i + 1, top, 0), (i + 1, top, 1), (i, top, 1)]); // step top
        b.quad([(i + 1, top - 1, 0), (i + 1, top - 1, 1), (i + 1, top, 1), (i + 1, top, 0)]); // riser
        b.quad([(i, 0, 0), (i, 0, 1), (i + 1, 0, 1), (i + 1, 0, 0)]); // bottom
    }
    for j in 0..n {
        b.quad([(0, j, 0), (0, j + 1, 0), (0, j + 1, 1), (0, j, 1)]); // back wall
    }
    Ok(b.mesh)
}
