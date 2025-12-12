use std::collections::{HashSet};
use std::fs;

#[derive(Clone, Debug)]
struct Shape {
    // unique orientations; each is a vector of (x,y) offsets with (0,0) being the min-normalized origin
    variants: Vec<Vec<(i32, i32)>>,
    area: usize,
}

#[derive(Clone, Debug)]
struct Region {
    w: usize,
    h: usize,
    counts: Vec<usize>,
}

#[derive(Clone, Debug)]
struct Puzzle {
    shapes: Vec<Shape>,
    regions: Vec<Region>,
}

fn parse_input(s: &str) -> Puzzle {
    let mut lines = s.lines().peekable();
    // shapes stored by explicit index; may be sparse initially
    let mut raw_shapes: Vec<Option<Vec<(i32, i32)>>> = Vec::new();
    loop {
        let Some(line) = lines.peek().cloned() else { break };
        if line.trim().is_empty() { lines.next(); continue; }
        if line.contains('x') && line.contains(':') { break; }
        // Expecting an index line like "0:"
        let header = lines.next().unwrap();
        let idx: usize = header.trim_end_matches(':').parse().expect("shape index");
        let mut points = Vec::new();
        let mut y = 0i32;
        while let Some(&l) = lines.peek() {
            if l.trim().is_empty() { lines.next(); break; }
            // stop if next section is like "n:" (a digit and colon) — but we also accept grid lines of # and .
            let row = lines.next().unwrap();
            for (x, ch) in row.chars().enumerate() {
                if ch == '#' { points.push((x as i32, y)); }
            }
            y += 1;
        }
        // normalize
        let minx = points.iter().map(|p| p.0).min().unwrap_or(0);
        let miny = points.iter().map(|p| p.1).min().unwrap_or(0);
        for p in &mut points { p.0 -= minx; p.1 -= miny; }
        if raw_shapes.len() <= idx { raw_shapes.resize(idx+1, None); }
        raw_shapes[idx] = Some(points);
        // If next is blank, it will be handled at top
    }

    // parse regions
    let mut regions = Vec::new();
    for line in lines {
        let t = line.trim();
        if t.is_empty() { continue; }
        let Some((wh, rest)) = t.split_once(':') else { continue; };
        let (w_str, h_str) = wh.split_once('x').expect("region WxH");
        let w: usize = w_str.trim().parse().unwrap();
        let h: usize = h_str.trim().parse().unwrap();
        let counts: Vec<usize> = rest
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        regions.push(Region { w, h, counts });
    }

    // build shapes with unique orientations
    let shapes: Vec<Shape> = raw_shapes
        .into_iter()
        .map(|opt| {
            let pts = opt.unwrap_or_else(|| Vec::new());
            build_shape_variants(&pts)
        })
        .collect();

    Puzzle { shapes, regions }
}

fn build_shape_variants(points: &[(i32, i32)]) -> Shape {
    let mut set: HashSet<Vec<(i32, i32)>> = HashSet::new();
    // Generate 8 dihedral transforms: 4 rotations, each with optional flip across Y-axis
    for flip in [false, true] {
        for rot in 0..4 {
            let mut v: Vec<(i32, i32)> = points.iter().map(|&(x0, y0)| {
                // rotation
                let (mut x, y) = match rot {
                    0 => ( x0,  y0),
                    1 => (-y0,  x0),
                    2 => (-x0, -y0),
                    _ => ( y0, -x0), // rot 270
                };
                if flip { x = -x; }
                (x, y)
            }).collect();
            normalize_points(&mut v);
            v.sort_unstable();
            set.insert(v);
        }
    }
    let mut variants: Vec<Vec<(i32, i32)>> = set.into_iter().collect();
    variants.sort_by_key(|v| (v.len(), v.clone()));
    let area = variants.first().map(|v| v.len()).unwrap_or(0);
    Shape { variants, area }
}

fn normalize_points(v: &mut Vec<(i32, i32)>) {
    let minx = v.iter().map(|p| p.0).min().unwrap_or(0);
    let miny = v.iter().map(|p| p.1).min().unwrap_or(0);
    for p in v.iter_mut() { p.0 -= minx; p.1 -= miny; }
}

//fn gcd(mut a: usize, mut b: usize) -> usize { while b != 0 { let r = a % b; a = b; b = r; } a }

fn solve_region(shapes: &[Shape], region: &Region) -> bool {
    // Quick feasibility: total area match
    let needed_area: usize = shapes.iter().zip(region.counts.iter()).map(|(s,&c)| s.area * c).sum();
    let total_area = region.w * region.h;
    if needed_area > total_area { return false; }
    let mut allowed_empty = total_area - needed_area;

    let mut grid = vec![0u8; region.w * region.h];
    let mut remaining = region.counts.clone();
    // DFS with cell-first placement; no over-aggressive pruning
    fn backtrack(w: usize, h: usize, grid: &mut [u8], shapes: &[Shape], remaining: &mut [usize], allowed_empty: &mut usize) -> bool {
        let mut any = false;
        for &c in remaining.iter() { if c > 0 { any = true; break; } }
        if !any { return true; }

        // choose next empty cell (cell-first heuristic)
        let mut start = None;
        for i in 0..grid.len() { if grid[i] == 0 { start = Some(i); break; } }
        let idx = match start { Some(i) => i, None => return false };
        let sx = (idx % w) as i32;
        let sy = (idx / w) as i32;

        // Order shape indices by descending area (more constrained first)
        let mut order: Vec<usize> = (0..shapes.len()).filter(|&i| remaining[i] > 0).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(shapes[i].area));
        // Try place each shape/variant such that one of its cells covers (sx,sy)
        for &si in &order {
            let s = &shapes[si];
            for var in &s.variants {
                // For each cell in variant as anchor mapping to (sx,sy)
                for &(px, py) in var.iter() {
                    let offx = sx - px;
                    let offy = sy - py;
                    // bounds + overlap check, also collect indices
                    let mut cells: Vec<usize> = Vec::with_capacity(var.len());
                    let mut ok = true;
                    for &(vx, vy) in var.iter() {
                        let x = offx + vx;
                        let y = offy + vy;
                        if x < 0 || y < 0 { ok = false; break; }
                        let x = x as usize; let y = y as usize;
                        if x >= w || y >= h { ok = false; break; }
                        let gi = y * w + x;
                        if grid[gi] != 0 { ok = false; break; }
                        cells.push(gi);
                    }
                    if !ok { continue; }
                    // place
                    for &gi in cells.iter() { grid[gi] = 1; }
                    remaining[si] -= 1;
                    if backtrack(w, h, grid, shapes, remaining, allowed_empty) { return true; }
                    // undo
                    remaining[si] += 1;
                    for &gi in cells.iter() { grid[gi] = 0; }
                }
            }
        }
        // Also allow leaving this cell empty if we still can
        if *allowed_empty > 0 {
            grid[idx] = 2; // mark as permanently empty
            *allowed_empty -= 1;
            let ok = backtrack(w, h, grid, shapes, remaining, allowed_empty);
            *allowed_empty += 1;
            grid[idx] = 0;
            if ok { return true; }
        }
        false
    }

    backtrack(region.w, region.h, &mut grid, shapes, &mut remaining, &mut allowed_empty)
}

// component check removed in simplified solver

fn solve(input: &str) -> usize {
    let puzzle = parse_input(input);
    let mut count = 0usize;
    for region in &puzzle.regions {
        if solve_region(&puzzle.shapes, region) { count += 1; }
    }
    count
}

fn main() {
    let input = fs::read_to_string("input.txt").expect("read input.txt");
    let ans = solve(&input);
    println!("{}", ans);
}

#[cfg(test)]
mod tests {
    use super::*;
    
    fn first_cell_candidates(shapes: &[Shape], w: usize, h: usize) -> usize {
        let mut grid = vec![0u8; w*h];
        let mut start = 0usize;
        while start < grid.len() && grid[start] != 0 { start += 1; }
        if start==grid.len() { return 0; }
        let sx = (start % w) as i32; let sy = (start / w) as i32;
        let mut cnt = 0usize;
        for (si, s) in shapes.iter().enumerate() {
            let _ = si;
            for var in &s.variants {
                for &(px, py) in var.iter() {
                    let offx = sx - px; let offy = sy - py;
                    let mut ok = true;
                    for &(vx, vy) in var.iter() {
                        let x = offx + vx; let y = offy + vy;
                        if x < 0 || y < 0 { ok=false; break; }
                        let x = x as usize; let y = y as usize;
                        if x>=w || y>=h { ok=false; break; }
                    }
                    if ok { cnt += 1; }
                }
            }
        }
        cnt
    }
    #[test]
    fn sample_works() {
        let s = std::fs::read_to_string("sample.txt").expect("read sample.txt");
        assert_eq!(solve(&s), 2);
    }

    #[test]
    fn parse_shapes_ok() {
        let s = std::fs::read_to_string("sample.txt").expect("read sample.txt");
        let p = parse_input(&s);
        assert_eq!(p.shapes.len(), 6);
        assert_eq!(p.regions.len(), 3);
    }

    #[test]
    fn tiny_case_4x4_two_shape4() {
        // Construct a minimal input with just shape 4 and a 4x4 region requesting 2 of it.
        let input = "4:\n###\n#..\n###\n\n4x4: 0 0 0 0 2 0\n";
        let p = parse_input(input);
        assert_eq!(p.shapes.len(), 5);
        assert_eq!(p.shapes[4].area, 7);
        assert!(!p.shapes[4].variants.is_empty());
        assert_eq!(p.regions.len(), 1);
        assert!(first_cell_candidates(&p.shapes, 4, 4) > 0);
        assert!(solve_region(&p.shapes, &p.regions[0]));
    }

    #[test]
    fn sample_first_region_true() {
        let s = std::fs::read_to_string("sample.txt").expect("read sample.txt");
        let p = parse_input(&s);
        assert!(solve_region(&p.shapes, &p.regions[0]));
    }
}
