#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use crate::{generation::CORNER_DIRECTIONS, state::ShipState};
use ::clues::Clue;
use conformance::{Chart, GenError};
use geometry::{Cell, DefaultMap, Map, Terrain, visible};
use islandtrait::island::{HistoryResponse, Island, IslandResponse, MoorResponse, RepairHullResponse};
use messages::harness_prelude::Outcome;
use messages::messages::info_types::{Action, ShipStanding};
use shared::{IslandId, Params, Round, Seed, ShipId};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
};
use views::{EntityId, Event, KeyedSource, Rejection, Report, ShipView, SpectatorView};
use wind::wind_at;

mod clues;
mod generation;
mod island;
mod state;

pub struct GameChart {
    map: DefaultMap,
    treasure: Cell,
    weather_seed: u64,
    params: Params,
    ships: [ShipState; 6],
    islands: BTreeMap<IslandId, Box<dyn Island>>,
    round: Round,
    last_report: Vec<Report>,
    report: Vec<Report>,
    outcome: Option<Outcome>,
    world_clues: Vec<Clue>,
}

impl GameChart {
    fn ship_state(&self, ship: ShipId) -> &ShipState {
        self.ships.get(usize::from(ship.0)).unwrap()
    }

    //? is this the best solution?
    fn ship_state_mut(&mut self, ship: ShipId) -> &mut ShipState {
        self.ships.get_mut(usize::from(ship.0)).unwrap()
    }

    fn afloat_ship_at(&self, cell: Cell) -> Option<ShipId> {
        self.ships
            .iter()
            .find(|s| !self.is_sunken(s.id) && s.pos == cell)
            .map(|s| s.id)
    }

    fn island(&self, id: IslandId) -> Option<&dyn Island> {
        self.islands.get(&id).map(AsRef::as_ref)
    }

    fn build_ranking(&self) -> [ShipStanding; 6] {
        let mut ranking: [ShipStanding; 6] = std::array::from_fn(|i| {
            let ship = &self.ships[i];
            let full_count = if ship.sunk_round.is_some() {
                ship.full_clues_when_sunk.unwrap_or(0)
            } else {
                ship.clues.iter().filter(|c| self.world_clues.contains(c)).count()
            };
            ShipStanding {
                ship: ship.id,
                full_clues: u8::try_from(full_count).unwrap_or(u8::MAX),
                sunk_round: ship.sunk_round,
            }
        });
        ranking.sort_by(|a, b| b.full_clues.cmp(&a.full_clues).then_with(|| a.ship.cmp(&b.ship)));
        ranking
    }

    //TODO: remove, hacky
    #[must_use]
    pub fn map_as_default_map(&self) -> &DefaultMap {
        &self.map
    }
}

#[derive(Debug)]
struct ShipArray<T>([Option<T>; 6]); //? change this if shipview needs to contain itself

impl<T: Debug + Send> KeyedSource for ShipArray<T> {
    type Key = ShipId;
    type Value = Option<T>;

    fn iter(&self) -> Box<dyn Iterator<Item = (Self::Key, &Self::Value)> + '_> {
        Box::new(self.0.iter().enumerate().map(|(i, val)| (ShipId::from_index(i), val)))
    }

    fn get(&self, key: Self::Key) -> &Self::Value {
        &self.0[key.index()]
    }
}

#[derive(Debug)]
pub struct MyValidatedAction {
    action: Action,
    ship_id: ShipId,
}

#[allow(unused)]
impl Chart for GameChart {
    type ValidatedAction = MyValidatedAction;

    fn generate(seed: Seed, params: &Params) -> Result<Self, GenError> {
        generation::generate(seed, params)
    }

    #[allow(clippy::too_many_lines)] //TODO: remove, temporary fix
    fn validate(&self, ship: ShipId, action: &Action) -> Result<Self::ValidatedAction, Rejection> {
        let actor = self.ship_state(ship);
        if self.is_sunken(ship) {
            return Err(Rejection::TargetHasSunk);
        }

        match *action {
            Action::Move { to } => {
                if !self.map.contains(to) {
                    return Err(Rejection::OutsideArchipelago);
                }
                let dir = CORNER_DIRECTIONS
                    .into_iter()
                    .find(|&d| actor.pos.neighbour(d) == to)
                    .ok_or(Rejection::NotANeighbour)?;

                let terrain = self.map.terrain(to).ok_or(Rejection::OutsideArchipelago)?;
                let is_rock = match terrain {
                    Terrain::Clear => false,
                    Terrain::Rock => true,
                    Terrain::Island(_) | Terrain::Cliff => return Err(Rejection::CellIsLand),
                };

                let wind = wind_at(self.weather_seed, self.round);
                if dir.relative_angle(
                    /// Ordered sequence of round reports recording actions and events observed by ships.
                    wind,
                ) == 3
                {
                    return Err(Rejection::AgainstTheWind);
                }

                if let Some(occupant) = self.afloat_ship_at(to) {
                    return Err(Rejection::CellOccupied);
                }
            }

            Action::Moor { island } => {
                let isl = self.island(island).ok_or(Rejection::NoBerth)?; //? underspecified?
                let adjacent = actor
                    .pos
                    .neighbours()
                    .into_iter()
                    .any(|n| self.map.terrain(n) == Some(Terrain::Island(island)));
                if !adjacent {
                    return Err(Rejection::NoBerth); //? underspecified?
                }
                match isl.can_moor(ship) {
                    MoorResponse::Accepted => {
                        return Ok(MyValidatedAction {
                            action: *action,
                            ship_id: ship,
                        });
                    }
                    MoorResponse::NoBerth => return Err(Rejection::NoBerth),
                    MoorResponse::Refused | _ => return Err(Rejection::IslandRefused),
                }
            }

            Action::AskClue => {
                let island = actor.moored_at.ok_or(Rejection::NotMoored)?;
            }

            Action::Bombard { target } => {
                if target == ship {
                    return Err(Rejection::TargetHasSunk); //? underspecified?
                }
                let tgt = self.ship_state(target);
                if self.is_sunken(tgt.id) {
                    return Err(Rejection::TargetHasSunk);
                }
                if actor.pos.distance(tgt.pos) > self.params.bombard_range {
                    return Err(Rejection::OutOfRange);
                }
                if !visible(&self.map, actor.pos, tgt.pos, self.params.vision_range) {
                    return Err(Rejection::NotVisible);
                }
            }

            Action::ProposeAlliance { to } => {
                if to == ship {
                    return Err(Rejection::TargetHasSunk); //? underspecified? (AlreadyAllied is also possible)
                }
                let tgt = self.ship_state(to);
                if self.is_sunken(tgt.id) {
                    return Err(Rejection::TargetHasSunk);
                }
                if let Some(ally) = actor.ally {
                    return Err(Rejection::AlreadyAllied { with: ally }); //? underspecified?
                }
            }

            Action::AcceptAlliance { proposer } => {
                if proposer == ship {
                    return Err(Rejection::TargetHasSunk); //? underspecified? (AlreadyAllied is also possible)
                }
                let prop = self.ship_state(proposer);
                if self.is_sunken(prop.id) {
                    return Err(Rejection::TargetHasSunk);
                }
                if let Some(ally) = actor.ally {
                    return Err(Rejection::AlreadyAllied { with: ally });
                }
                if prop.ally.is_some() || prop.outgoing_proposal != Some(ship) {
                    return Err(Rejection::NoSuchProposal);
                }
            }

            Action::BreakAlliance => {
                if actor.ally.is_none() {
                    return Err(Rejection::NotAllied);
                }
            }

            Action::Declare | Action::Hold => {}
            _ => unreachable!(), //?
        }

        Ok(Self::ValidatedAction {
            action: *action,
            ship_id: ship,
        })
    }

    #[allow(clippy::too_many_lines)]
    fn apply(&mut self, validated: Self::ValidatedAction) {
        let ship_id = validated.ship_id;
        if usize::from(ship_id.0) >= self.ships.len() || self.is_sunken(ship_id) || self.outcome.is_some() {
            return;
        }

        let range = self.params.vision_range;
        let round = self.round;

        match validated.action {
            Action::Move { to } => {
                if let Some(island_id) = self.ship_state_mut(ship_id).moored_at.take()
                    && let Some(isl) = self.islands.get_mut(&island_id)
                {
                    isl.leave_berth(ship_id);
                }

                self.ship_state_mut(ship_id).pos = to;

                if self.map.terrain(to) == Some(Terrain::Rock) {
                    let observers: BTreeSet<ShipId> = self
                        .ships
                        .iter()
                        .filter(|s| {
                            !self.is_sunken(s.id)
                                && (visible(&self.map, s.pos, to, range)
                                    || s.ally.is_some_and(|a| {
                                        let ally = self.ship_state(a);
                                        !self.is_sunken(ally.id) && visible(&self.map, ally.pos, to, range)
                                    }))
                        })
                        .map(|s| s.id)
                        .collect();

                    self.report.push(Report {
                        to: observers.clone(),
                        event: Event::StruckRock { ship: ship_id },
                    });

                    let rock_damage = self.params.hull_strength.div_ceil(2);
                    let hull_left = {
                        let actor = self.ship_state_mut(ship_id);
                        actor.hull = actor.hull.saturating_sub(rock_damage);
                        actor.hull
                    };

                    if hull_left == 0 {
                        let mut sunk_to = observers;
                        sunk_to.insert(ship_id);

                        let full_count = self
                            .ship_state(ship_id)
                            .clues
                            .iter()
                            .filter(|c| self.world_clues.contains(c))
                            .count();

                        let ally_opt = {
                            let actor = self.ship_state_mut(ship_id);
                            actor.sunk_round = Some(round);
                            actor.full_clues_when_sunk = Some(full_count);
                            actor.outgoing_proposal = None;
                            actor.clues.clear();
                            actor.ally.take()
                        };

                        if let Some(ally_id) = ally_opt {
                            self.ship_state_mut(ally_id).ally = None;
                        }
                        for s in &mut self.ships {
                            if s.outgoing_proposal == Some(ship_id) {
                                s.outgoing_proposal = None;
                            }
                        }

                        self.report.push(Report {
                            to: sunk_to,
                            event: Event::Sunk {
                                ship: ship_id,
                                by: None,
                            },
                        });
                    }
                }
            }

            Action::Moor { island } => {
                self.ship_state_mut(ship_id).moored_at = Some(island);
                let private = BTreeSet::from([ship_id]);
                self.report.push(Report {
                    to: private.clone(),
                    event: Event::Moored { island },
                });

                let island_responses = self.islands.get_mut(&island).map(|isl| {
                    isl.moor(ship_id);
                    (isl.repair_hull(ship_id), isl.ask_history(ship_id))
                });

                if let Some((repair_resp, history_resp)) = island_responses {
                    if let RepairHullResponse::Accepted(points) = repair_resp {
                        let max_hull = self.params.hull_strength;
                        let (old_hull, new_hull) = {
                            let actor = self.ship_state_mut(ship_id);
                            let old = actor.hull;
                            actor.hull = actor.hull.saturating_add(points).min(max_hull);
                            (old, actor.hull)
                        };
                        if new_hull > old_hull {
                            self.report.push(Report {
                                to: private.clone(),
                                event: Event::Repaired { island, hull: new_hull },
                            });
                        }
                    }

                    if let HistoryResponse::Accepted(mut visits) = history_resp {
                        visits.retain(|id, _| usize::from(id.0) < self.ships.len());
                        self.report.push(Report {
                            to: private,
                            event: Event::Visitors { island, visits },
                        });
                    }
                }
            }

            Action::AskClue => {
                if let Some(island) = self.ship_state(ship_id).moored_at
                    && let Some(isl) = self.islands.get_mut(&island)
                {
                    let answer = isl.ask_clue(ship_id);
                    if let IslandResponse::Respond(clue) = &answer {
                        let actor = self.ship_state_mut(ship_id);
                        if !actor.clues.contains(clue) {
                            actor.clues.insert(*clue);
                        }
                    }
                    self.report.push(Report {
                        to: BTreeSet::from([ship_id]),
                        event: Event::Answered { island, answer },
                    });
                }
            }

            Action::Bombard { target } => {
                let tgt_pos = self.ship_state(target).pos;
                let observers: BTreeSet<ShipId> = self
                    .ships
                    .iter()
                    .filter(|s| {
                        !self.is_sunken(s.id)
                            && (visible(&self.map, s.pos, tgt_pos, range)
                                || s.ally.is_some_and(|a| {
                                    let ally = self.ship_state(a);
                                    !self.is_sunken(ally.id) && visible(&self.map, ally.pos, tgt_pos, range)
                                }))
                    })
                    .map(|s| s.id)
                    .collect();

                self.report.push(Report {
                    to: observers.clone(),
                    event: Event::Fired { by: ship_id, target },
                });

                let hull_left = {
                    let tgt = self.ship_state_mut(target);
                    tgt.hull = tgt.hull.saturating_sub(1);
                    tgt.hull
                };

                self.report.push(Report {
                    to: observers.clone(),
                    event: Event::Hit { target, hull_left },
                });

                if hull_left == 0 {
                    let mut sunk_to = observers;
                    sunk_to.insert(target);

                    let full_count = self
                        .ship_state(target)
                        .clues
                        .iter()
                        .filter(|c| self.world_clues.contains(c))
                        .count();

                    let (stolen, ally_opt, moored_opt) = {
                        let tgt = self.ship_state_mut(target);
                        tgt.sunk_round = Some(round);
                        tgt.full_clues_when_sunk = Some(full_count);
                        tgt.outgoing_proposal = None;
                        (std::mem::take(&mut tgt.clues), tgt.ally.take(), tgt.moored_at.take())
                    };

                    if let Some(island_id) = moored_opt
                        && let Some(isl) = self.islands.get_mut(&island_id)
                    {
                        isl.leave_berth(target);
                    }
                    if let Some(ally_id) = ally_opt {
                        self.ship_state_mut(ally_id).ally = None;
                    }
                    for s in &mut self.ships {
                        if s.outgoing_proposal == Some(target) {
                            s.outgoing_proposal = None;
                        }
                    }

                    let inherited_set: BTreeSet<Clue> = stolen.into_iter().collect();
                    let killer = self.ship_state_mut(ship_id);
                    for &c in &inherited_set {
                        if !killer.clues.contains(&c) {
                            killer.clues.insert(c);
                        }
                    }

                    self.report.push(Report {
                        to: sunk_to,
                        event: Event::Sunk {
                            ship: target,
                            by: Some(ship_id),
                        },
                    });
                    if !inherited_set.is_empty() {
                        self.report.push(Report {
                            to: BTreeSet::from([ship_id]),
                            event: Event::Inherited {
                                from: target,
                                clues: inherited_set,
                            },
                        });
                    }
                }
            }

            Action::ProposeAlliance { to } => {
                self.ship_state_mut(ship_id).outgoing_proposal = Some(to);
            }

            Action::AcceptAlliance { proposer } => {
                {
                    let accepter = self.ship_state_mut(ship_id);
                    accepter.ally = Some(proposer);
                    accepter.outgoing_proposal = None;
                }
                {
                    let prop = self.ship_state_mut(proposer);
                    prop.ally = Some(ship_id);
                    prop.outgoing_proposal = None;
                }
                for s in &mut self.ships {
                    if s.outgoing_proposal == Some(ship_id) || s.outgoing_proposal == Some(proposer) {
                        s.outgoing_proposal = None;
                    }
                }

                let afloat: BTreeSet<ShipId> = self
                    .ships
                    .iter()
                    .filter(|s| !self.is_sunken(s.id))
                    .map(|s| s.id)
                    .collect();
                self.report.push(Report {
                    to: afloat,
                    event: Event::AllianceFormed {
                        proposer,
                        accepter: ship_id,
                    },
                });
            }

            Action::BreakAlliance => {
                if let Some(with) = self.ship_state_mut(ship_id).ally.take() {
                    self.ship_state_mut(with).ally = None;
                    let afloat: BTreeSet<ShipId> = self
                        .ships
                        .iter()
                        .filter(|s| !self.is_sunken(s.id))
                        .map(|s| s.id)
                        .collect();
                    self.report.push(Report {
                        to: afloat,
                        event: Event::AllianceBroken { by: ship_id, with },
                    });
                }
            }

            Action::Declare => {
                let cell = self.ship_state(ship_id).pos;
                let afloat: BTreeSet<ShipId> = self
                    .ships
                    .iter()
                    .filter(|s| !self.is_sunken(s.id))
                    .map(|s| s.id)
                    .collect();
                self.report.push(Report {
                    to: afloat,
                    event: Event::Declared { ship: ship_id, cell },
                });

                if cell == self.treasure {
                    self.outcome = Some(Outcome::Declared {
                        winner: ship_id,
                        treasure: self.treasure,
                    });
                }
            }

            _ => {} // also chatches Hold.
        }
    }

    fn advance_round(&mut self) -> Vec<Report> {
        self.round += 1;

        for island in self.islands.values_mut() {
            island.round_advance(self.round);
        }

        if self.outcome.is_none() {
            if self.round > self.params.round_cap {
                self.outcome = Some(Outcome::RoundCap {
                    ranking: self.build_ranking(),
                });
            } else if self.ships.iter().all(|s| self.is_sunken(s.id)) {
                self.outcome = Some(Outcome::AllSunk {
                    ranking: self.build_ranking(),
                });
            }
        }

        self.last_report = std::mem::take(&mut self.report);
        self.last_report.clone()
    }

    fn view_for(&self, ship: ShipId) -> Option<ShipView> {
        if self.is_sunken(ship) {
            return None;
        }

        let actor = self.ship_state(ship);
        let range = self.params.vision_range;
        let mut visible_cells = BTreeSet::new();
        for c in actor.pos.disc(range) {
            if self.map.contains(c) && visible(&self.map, actor.pos, c, range) {
                //? is map.contains needed? ask michele
                visible_cells.insert(c);
            }
        }
        if let Some(ally_id) = actor.ally {
            let ally = self.ship_state(ally_id);
            if !self.is_sunken(ally.id) {
                for c in ally.pos.disc(range) {
                    if self.map.contains(c) && visible(&self.map, ally.pos, c, range) {
                        //? is map.contains needed? ask michele
                        visible_cells.insert(c);
                    }
                }
            }
        }

        let mut visible_ships: [Option<Cell>; 6] = [None; 6]; //TODO: probably change array to map
        self.ships.iter().enumerate().for_each(|(i, s)| {
            if !self.is_sunken(s.id) && visible_cells.contains(&s.pos) {
                visible_ships[i] = Some(s.pos);
            }
        });

        Some(ShipView {
            ship_position: Box::new(ShipArray(visible_ships)),
            ship_status: actor.get_ship_status(),
        })
    }

    fn spectator_view(&self) -> SpectatorView {
        //TODO: should probably implement ShipArray directly
        let mut ship_position: [Option<Cell>; 6] = [None; 6];
        self.ships.iter().enumerate().for_each(|(i, s)| {
            if !self.is_sunken(s.id) {
                ship_position[i] = Some(s.pos);
            }
        });

        let mut ship_views: [Option<ShipView>; 6] = [const { None }; 6];
        self.ships
            .iter()
            .enumerate()
            .for_each(|(i, s)| ship_views[i] = self.view_for(s.id));

        //? hacky?
        let events = if self.report.is_empty() {
            self.last_report.clone()
        } else {
            self.report.clone()
        };

        SpectatorView {
            ship_position: Box::new(ShipArray(ship_position)),
            ship_views: Box::new(ShipArray(ship_views)),
            events,
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.outcome.clone()
    }

    fn params(&self) -> Params {
        self.params
    }

    fn map(&self) -> &impl Map {
        &self.map
    }

    fn weather_seed(&self) -> Seed {
        self.weather_seed
    }

    fn round(&self) -> Round {
        self.round
    }

    fn is_sunken(&self, ship_id: ShipId) -> bool {
        match self.ship_state(ship_id).get_ship_status() {
            views::ShipStatus::Afloat { .. } => false,
            views::ShipStatus::Sunk { .. } => true,
        }
    }

    //TODO: check if this is what is supposed to do
    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        let ship = self.ship_state_mut(to);
        for clue in clues {
            if !ship.clues.contains(clue) {
                ship.clues.insert(*clue);
            }
        }
    }
}
