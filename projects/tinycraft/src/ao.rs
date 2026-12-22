use crate::BlockType;
use std::collections::HashMap;

fn occludes(b: &BlockType) -> bool {
    !matches!(b, BlockType::Water | BlockType::Glass | BlockType::Ice)
}

pub fn compute_ao(blocks: &HashMap<(i32, i32, i32), BlockType>, pos: (i32, i32, i32)) -> [f32; 2] {
    let (x, y, z) = pos;
    if let Some(b) = blocks.get(&pos) {
        if !occludes(b) {
            return [16777215.0, 16777215.0];
        }
    }

    let solid = |dx: i32, dy: i32, dz: i32| -> bool {
        match blocks.get(&(x + dx, y + dy, z + dz)) {
            Some(b) => occludes(b),
            None => false,
        }
    };

    let faces: [(i32, i32, i32, (i32, i32, i32), (i32, i32, i32)); 6] = [
        (1, 0, 0, (0, 0, 1), (0, 1, 0)),
        (-1, 0, 0, (0, 0, 1), (0, 1, 0)),
        (0, 1, 0, (1, 0, 0), (0, 0, 1)),
        (0, -1, 0, (1, 0, 0), (0, 0, 1)),
        (0, 0, 1, (1, 0, 0), (0, 1, 0)),
        (0, 0, -1, (1, 0, 0), (0, 1, 0)),
    ];

    let mut ao0: u32 = 0;
    let mut ao1: u32 = 0;

    for (f, &(nx, ny, nz, u, v)) in faces.iter().enumerate() {
        let slot = f % 3;
        for iv in 0..2 {
            for iu in 0..2 {
                let su = if iu == 0 { -1 } else { 1 };
                let sv = if iv == 0 { -1 } else { 1 };

                let side1 = solid(
                    nx + u.0 * su,
                    ny + u.1 * su,
                    nz + u.2 * su,
                );
                let side2 = solid(
                    nx + v.0 * sv,
                    ny + v.1 * sv,
                    nz + v.2 * sv,
                );
                let diag = solid(
                    nx + u.0 * su + v.0 * sv,
                    ny + u.1 * su + v.1 * sv,
                    nz + u.2 * su + v.2 * sv,
                );

                let val: u32 = if side1 && side2 {
                    0
                } else {
                    3 - (side1 as u32 + side2 as u32 + diag as u32)
                };

                let c = (iu + 2 * iv) as usize;
                let bit = (slot * 4 + c) * 2;
                if f < 3 {
                    ao0 |= val << bit;
                } else {
                    ao1 |= val << bit;
                }
            }
        }
    }

    [ao0 as f32, ao1 as f32]
}

pub fn invalidate_ao(cache: &mut HashMap<(i32, i32, i32), [f32; 2]>, pos: (i32, i32, i32)) {
    let (x, y, z) = pos;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                cache.remove(&(x + dx, y + dy, z + dz));
            }
        }
    }
}
