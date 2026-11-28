//! Generador determinista de niveles 2D verificados por BFS (0 tokens) con salida Luau.

use std::collections::{HashSet, VecDeque};

use super::SolvableLevelReport;

/// Genera una cuadrícula 2D de mazmorra/obby garantizando mediante BFS un camino navegable
/// desde `start` hasta `goal`, devolviendo el mapa ASCII y un script constructor Luau.
pub fn generate_solvable_level(
    width: usize,
    height: usize,
    seed: u64,
    wall_density_pct: u8,
) -> SolvableLevelReport {
    let w = width.clamp(6, 32);
    let h = height.clamp(6, 32);
    let density = wall_density_pct.clamp(10, 55) as u64;
    let start = (1usize, 1usize);
    let goal = (w - 2, h - 2);

    // PRNG xorshift64 determinista para reproducibilidad exacta entre Windows, Linux y macOS.
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).max(1);
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    let mut grid = vec![vec!['.'; w]; h];
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                grid[y][x] = '#';
            } else if (x, y) != start && (x, y) != goal && (next_u64() % 100) < density {
                grid[y][x] = '#';
            }
        }
    }

    let mut steps = bfs_shortest_path(&grid, start, goal);
    if steps.is_none() {
        let (mut cx, mut cy) = start;
        while (cx, cy) != goal {
            grid[cy][cx] = '.';
            if cx < goal.0 && (cy == goal.1 || next_u64() % 2 == 0) {
                cx += 1;
            } else if cy < goal.1 {
                cy += 1;
            }
        }
        grid[goal.1][goal.0] = '.';
        steps = bfs_shortest_path(&grid, start, goal);
    }
    let shortest = steps.unwrap_or(0);
    grid[start.1][start.0] = 'S';
    grid[goal.1][goal.0] = 'G';

    let ascii_map = grid
        .iter()
        .map(|row| row.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");

    let rows_luau = grid
        .iter()
        .map(|row| format!("    \"{}\",", row.iter().collect::<String>()))
        .collect::<Vec<_>>()
        .join("\n");
    let roblox_luau = format!(
        "-- Auto-generated BFS-verified Roblox level (seed={seed}, {w}x{h}, shortest={shortest} steps)\n\
         local CELL = 8\n\
         local MAP = {{\n{rows_luau}\n}}\n\
         local folder = Instance.new('Folder'); folder.Name = 'GeneratedLevel_{seed}'; folder.Parent = workspace\n\
         for z, row in ipairs(MAP) do\n\
             for x = 1, #row do\n\
                 local ch = string.sub(row, x, x)\n\
                 local p = Instance.new('Part')\n\
                 p.Anchored = true\n\
                 p.Size = (ch == '#') and Vector3.new(CELL, 10, CELL) or Vector3.new(CELL, 1, CELL)\n\
                 p.Position = Vector3.new(x * CELL, (ch == '#') and 5 or 0, z * CELL)\n\
                 if ch == 'S' then p.Color = Color3.fromRGB(60, 220, 110) elseif ch == 'G' then p.Color = Color3.fromRGB(255, 200, 40) end\n\
                 p.Parent = folder\n\
             end\n\
         end"
    );

    SolvableLevelReport {
        width: w,
        height: h,
        seed,
        start,
        goal,
        shortest_path_steps: shortest,
        ascii_map,
        roblox_luau,
    }
}

fn bfs_shortest_path(grid: &[Vec<char>], start: (usize, usize), goal: (usize, usize)) -> Option<usize> {
    let h = grid.len();
    let w = grid.first()?.len();
    let mut q = VecDeque::new();
    let mut visited = HashSet::new();
    q.push_back((start.0, start.1, 0usize));
    visited.insert(start);
    while let Some((x, y, d)) = q.pop_front() {
        if (x, y) == goal {
            return Some(d);
        }
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h && grid[ny][nx] != '#' && visited.insert((nx, ny)) {
                q.push_back((nx, ny, d + 1));
            }
        }
    }
    None
}
