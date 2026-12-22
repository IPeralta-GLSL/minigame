use png::Decoder;
use std::io::Cursor;

const CELL: i32 = 4;
const THICK: i32 = 2;
const BASE_Y: i32 = 40;

fn push_quad(out: &mut Vec<f32>, p0: (f32, f32, f32), p1: (f32, f32, f32), p2: (f32, f32, f32), p3: (f32, f32, f32), shadow: f32) {
    for p in [p0, p1, p2, p0, p2, p3] {
        out.push(p.0);
        out.push(p.1);
        out.push(p.2);
        out.push(shadow);
    }
}

pub fn build_cloud_mesh() -> Vec<f32> {
    let bytes = include_bytes!("../assets/Sky/clouds.png");
    let decoder = Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("clouds png read_info");
    let size = reader.output_buffer_size().expect("clouds png size");
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).expect("clouds png frame");
    let w = info.width as i32;
    let h = info.height as i32;
    let rgba = &buf;

    let mut grid = vec![false; (w * h) as usize];
    for i in 0..(w * h) as usize {
        if rgba[i * 4 + 3] >= 50 {
            grid[i] = true;
        }
    }

    let occupied = |cx: i32, cz: i32| -> bool {
        let x = cx.rem_euclid(w) as usize;
        let z = cz.rem_euclid(h) as usize;
        grid[z * w as usize + x]
    };

    let mut out: Vec<f32> = Vec::new();
    let y0 = BASE_Y as f32;
    let y1 = (BASE_Y + THICK) as f32;

    for cz in 0..h {
        for cx in 0..w {
            if !occupied(cx, cz) {
                continue;
            }
            let x0 = (cx * CELL) as f32;
            let x1 = x0 + CELL as f32;
            let z0 = (cz * CELL) as f32;
            let z1 = z0 + CELL as f32;

            push_quad(&mut out, (x0, y1, z0), (x0, y1, z1), (x1, y1, z1), (x1, y1, z0), 1.0);
            push_quad(&mut out, (x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1), 0.7);

            if !occupied(cx + 1, cz) {
                push_quad(&mut out, (x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0), 0.85);
            }
            if !occupied(cx - 1, cz) {
                push_quad(&mut out, (x0, y0, z1), (x0, y0, z0), (x0, y1, z0), (x0, y1, z1), 0.85);
            }
            if !occupied(cx, cz + 1) {
                push_quad(&mut out, (x1, y0, z1), (x0, y0, z1), (x0, y1, z1), (x1, y1, z1), 0.75);
            }
            if !occupied(cx, cz - 1) {
                push_quad(&mut out, (x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0), 0.75);
            }
        }
    }

    out
}
