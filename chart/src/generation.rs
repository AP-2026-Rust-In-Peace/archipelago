use crate::clues::generate_clues;
use crate::clues::is_solvable;
use crate::island::SimpleIsland;
use crate::{GameChart, ShipState};
use conformance::GenErrItem;
use conformance::GenError;
use geometry::{Cell, DefaultMap, Direction, Terrain};
use islandtrait::island::Island;
use islandtrait::island::{IslandInit};
use rand::{Rng, RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use shared::{IslandId, Params, Seed};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const MAX_GEN_ATTEMPTS: u64 = 1000;
const MAX_ARCHIPELAGO_RADIUS: u32 = (i32::MAX / 2).cast_unsigned();

pub const CORNER_DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

pub(crate) fn generate(seed: Seed, params: &Params) -> Result<GameChart, GenError> {
    if params.archipelago_radius > MAX_ARCHIPELAGO_RADIUS {
        // conformance::GenError has no dedicated variant for it
        return Err(GenError::Unsolvable);
    }

    if params.archipelago_radius <= params.vision_range {
        return Err(GenError::VisionRangeTooHigh);
    }

    let (base_gen_seed, weather_seed) = derive_seeds(seed);
    
    let mut last_err = GenError::Unsolvable;
    for attempt in 0..MAX_GEN_ATTEMPTS {
        let mut rng = ChaCha8Rng::seed_from_u64(base_gen_seed.wrapping_add(attempt));

        let (map, treasure) = match generate_map(params, &mut rng) {
            Ok(res) => res,
            Err(err) => {
                last_err = err;
                continue;
            }
        };

        let clues = generate_clues(&map, treasure, params.island_count, &mut rng);

        if !is_solvable(&map, treasure, &clues) {
            last_err = GenError::Unsolvable;
            continue;
        }

        let mut islands: BTreeMap<IslandId, Box<dyn Island>> = BTreeMap::new();
        for (i, &clue) in (0u8..).zip(&clues) {
            let id = IslandId(i);
            let init = IslandInit {
                clue,
                seed: rng.next_u64(),
                params: *params,
            };
            islands.insert(id, Box::new(SimpleIsland::new(init)));
        }

        return Ok(GameChart {
            map,
            treasure,
            weather_seed,
            params: *params,
            ships: ShipState::new_all(params),
            islands,
            round: 1,
            last_report: Vec::new(),
            report: Vec::new(),
            outcome: None,
            world_clues: clues,
        });
    }

    Err(last_err)
}

fn derive_seeds(game_seed: u64) -> (u64, u64) {
    let mut master = ChaCha8Rng::seed_from_u64(game_seed);
    let gen_seed = master.next_u64();
    let weather_seed = master.next_u64();
    (gen_seed, weather_seed)
}

fn generate_map<R: Rng>(params: &Params, rng: &mut R) -> Result<(DefaultMap, Cell), GenError> {
    let r = params.archipelago_radius;
    let origin = Cell { q: 0, r: 0 };

    let mut cells: BTreeMap<Cell, Terrain> = origin.disc(r).map(|cell| (cell, Terrain::Clear)).collect();

    let mut forbidden = BTreeSet::new();
    for corner in spawn_corners(r) {
        forbidden.insert(corner);
        for n in corner.neighbours() {
            forbidden.insert(n);
        }
    }

    for i in 0..params.island_count {
        place_island(&mut cells, IslandId(i), &forbidden, rng).ok_or(GenError::CantPlace { item: GenErrItem::Island })?;
    }

    for _ in 0..params.cliff_count {
        place_cliff(&mut cells, &forbidden, rng).ok_or(GenError::CantPlace { item: GenErrItem::Cliff })?;
    }

    for _ in 0..params.rock_count {
        place_rock(&mut cells, &forbidden, rng).ok_or(GenError::CantPlace { item: GenErrItem::Rock })?;
    }

    if !is_clear_water_connected(&cells, r) {
        return Err(GenError::WaterNotConnected);
    }

    let treasure = place_treasure(&cells, &forbidden, rng).ok_or(GenError::CantPlace { item: GenErrItem::Treasure })?;
    let map = DefaultMap::try_new(r, cells).map_err(|_| GenError::Unsolvable)?;

    Ok((map, treasure))
}

pub(crate) fn spawn_corners(radius: u32) -> [Cell; 6] {
    let r = radius.cast_signed();
    CORNER_DIRECTIONS.map(|dir| {
        let (dq, dr) = dir.offset();
        Cell { q: dq * r, r: dr * r }
    })
}

fn place_island<R: Rng>(
    cells: &mut BTreeMap<Cell, Terrain>,
    id: IslandId,
    forbidden: &BTreeSet<Cell>,
    rng: &mut R,
) -> Option<()> {
    let candidates: Vec<Cell> = cells
        .keys()
        .copied()
        .filter(|&c| is_valid_land_cell(cells, c, forbidden))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let first = candidates[rng.random_range(0..candidates.len())];
    let target_size = rng.random_range(1..=3);
    let mut footprint = vec![first];

    while footprint.len() < target_size {
        let mut expansion_candidates = BTreeSet::new();
        for &c in &footprint {
            for n in c.neighbours() {
                if !footprint.contains(&n) && is_valid_land_cell(cells, n, forbidden) {
                    expansion_candidates.insert(n);
                }
            }
        }

        if expansion_candidates.is_empty() {
            break;
        }

        let exp_vec: Vec<Cell> = expansion_candidates.into_iter().collect();
        let next = exp_vec[rng.random_range(0..exp_vec.len())];
        footprint.push(next);
    }

    for c in footprint {
        cells.insert(c, Terrain::Island(id));
    }

    Some(())
}

fn place_cliff<R: Rng>(cells: &mut BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>, rng: &mut R) -> Option<()> {
    let candidates: Vec<Cell> = cells
        .keys()
        .copied()
        .filter(|&c| is_valid_land_cell(cells, c, forbidden))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let chosen = candidates[rng.random_range(0..candidates.len())];
    cells.insert(chosen, Terrain::Cliff);
    Some(())
}

fn place_rock<R: Rng>(cells: &mut BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>, rng: &mut R) -> Option<()> {
    let candidates: Vec<Cell> = cells
        .iter()
        .filter(|&(c, t)| *t == Terrain::Clear && !forbidden.contains(c))
        .map(|(&c, _)| c)
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let chosen = candidates[rng.random_range(0..candidates.len())];
    cells.insert(chosen, Terrain::Rock);
    Some(())
}

fn place_treasure<R: Rng>(cells: &BTreeMap<Cell, Terrain>, forbidden: &BTreeSet<Cell>, rng: &mut R) -> Option<Cell> {
    let candidates: Vec<Cell> = cells
        .iter()
        .filter(|&(&c, &t)| {
            t == Terrain::Clear
                && !forbidden.contains(&c)
                && !c
                    .neighbours()
                    .into_iter()
                    .any(|n| matches!(cells.get(&n), Some(Terrain::Island(_) | Terrain::Cliff)))
        })
        .map(|(&c, _)| c)
        .collect();

    if candidates.is_empty() {
        return None;
    }

    Some(candidates[rng.random_range(0..candidates.len())])
}

fn is_valid_land_cell(cells: &BTreeMap<Cell, Terrain>, cell: Cell, forbidden: &BTreeSet<Cell>) -> bool {
    if forbidden.contains(&cell) {
        return false;
    }
    if cells.get(&cell) != Some(&Terrain::Clear) {
        return false;
    }
    !cell
        .neighbours()
        .into_iter()
        .any(|n| matches!(cells.get(&n), Some(Terrain::Island(_))))
}

fn is_clear_water_connected(cells: &BTreeMap<Cell, Terrain>, radius: u32) -> bool {
    let total_clear = cells.values().filter(|&&t| t == Terrain::Clear).count();
    if total_clear == 0 {
        return false;
    }

    let start = Cell {
        q: radius.cast_signed(),
        r: 0,
    };
    if cells.get(&start) != Some(&Terrain::Clear) {
        return false;
    }

    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);

    while let Some(current) = queue.pop_front() {
        for neighbour in current.neighbours() {
            if cells.get(&neighbour) == Some(&Terrain::Clear) && visited.insert(neighbour) {
                queue.push_back(neighbour);
            }
        }
    }

    visited.len() == total_clear
}
