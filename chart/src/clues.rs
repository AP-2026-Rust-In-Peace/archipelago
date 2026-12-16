use std::collections::BTreeMap;
use clues::{Axis, Bound, Clue};
use geometry::{Cell, DefaultMap, Map, Terrain};
use rand::{Rng, RngExt};

pub(crate) fn is_solvable(map: &DefaultMap, treasure: Cell, clues: &[Clue]) -> bool {
    if !clues.iter().all(|c| c.holds(treasure)) {
        return false;
    }

    let mut matching = map
        .water_cells()
        .filter(|&cell| clues.iter().all(|c| c.holds(cell)));

    matching.next() == Some(treasure) && matching.next().is_none()
}

pub(crate) fn generate_clues<R: Rng>(
    map: &DefaultMap,
    treasure: Cell,
    island_count: u8,
    rng: &mut R,
) -> Vec<Clue> {
    let landmarks = island_landmarks(map);
    let mut pool = candidate_clues(treasure, &landmarks);
    let mut remaining: Vec<Cell> = map.water_cells().collect();
    let mut chosen = Vec::with_capacity(usize::from(island_count));

    for _ in 0..island_count {
        if pool.is_empty() {
            break;
        }

        let mut scored: Vec<(usize, usize)> = pool
            .iter()
            .enumerate()
            .map(|(idx, clue)| {
                let kept = remaining.iter().filter(|&&c| clue.holds(c)).count();
                (idx, kept)
            })
            .collect();

        scored.sort_by_key(|&(idx, kept)| (kept, idx));

        let top_k = scored.len().min(4);
        let (best_idx, _) = scored[rng.random_range(0..top_k)];
        let clue = pool.remove(best_idx);

        remaining.retain(|&c| clue.holds(c));
        chosen.push(clue);
    }

    chosen
}

fn candidate_clues(treasure: Cell, landmarks: &[Cell]) -> Vec<Clue> {
    let mut pool = Vec::new();

    for (axis, coord) in [
        (Axis::Q, treasure.q),
        (Axis::R, treasure.r),
        (Axis::S, treasure.s()),
    ] {
        pool.push(Clue::HalfPlane {
            axis,
            bound: Bound::AtLeast(coord),
        });
        pool.push(Clue::HalfPlane {
            axis,
            bound: Bound::AtMost(coord),
        });
    }

    for &lm in landmarks {
        let dist = treasure.distance(lm);
        pool.push(Clue::Within {
            centre: lm,
            radius: dist,
        });
        if dist > 0 {
            pool.push(Clue::Beyond {
                centre: lm,
                radius: dist - 1,
            });
        }
    }

    for &a in landmarks {
        let da = treasure.distance(a);
        for &b in landmarks {
            if da < treasure.distance(b) {
                pool.push(Clue::Nearer { a, b });
            }
        }
    }

    pool
}

fn island_landmarks(map: &DefaultMap) -> Vec<Cell> {
    let mut by_island = BTreeMap::new();
    let origin = Cell { q: 0, r: 0 };

    for cell in origin.disc(map.radius()) {
        if let Some(Terrain::Island(id)) = map.terrain(cell) {
            by_island.entry(id).or_insert(cell);
        }
    }

    by_island.into_values().collect()
}