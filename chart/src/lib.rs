#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use crate::{generation::CORNER_DIRECTIONS, state::ShipState};
use ::clues::Clue;
use conformance::{Chart, GenError};
use geometry::{Cell, DefaultMap, Map, Terrain, visible};
use islandtrait::island::{Island, MoorResponse};
use messages::harness_prelude::Outcome;
use messages::messages::info_types::Action;
use shared::{IslandId, Params, Round, Seed, ShipId};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
};
use views::{EntityId, KeyedSource, Rejection, Report, ShipView, SpectatorView};
use wind::wind_at;

mod clues;
mod generation;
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
                if actor.ally.is_some() {
                    return Err(Rejection::AlreadyAllied { with: to }); //? underspecified?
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
                if let Some(ally) = actor.ally
                /*|| prop.ally.is_some()
                //? shouldn't be double checked, right?*/
                {
                    return Err(Rejection::AlreadyAllied { with: ally });
                }
                if prop.outgoing_proposal != Some(ship) {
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

    fn apply(&mut self, validated: Self::ValidatedAction) {
        let mut actor: &mut ShipState = self.ship_state_mut(validated.ship_id);
        let ship_in_view: Vec<ShipId> = todo!();

        let report: Vec<Report> = match validated.action {
            Action::Move { to } => {
                actor.pos = to;
                Vec::new()
            }
            Action::Moor { island } => todo!(),
            Action::AskClue => todo!(),
            Action::Bombard { target } => {
                self.ship_state_mut(target).hull -= 1;
                /*vec![
                    Report {
                        to: BTreeSet::from(ship_in_view),
                        event: Event::Hit { target, hull_left:  }
                    },
                ]*/
                todo!()
            }
            Action::ProposeAlliance { to } => todo!(),
            Action::AcceptAlliance { proposer } => todo!(),
            Action::BreakAlliance => todo!(),
            Action::Declare => todo!(),
            Action::Hold => todo!(),
            _ => todo!(),
        };

        self.report.extend(report);
    }

    fn advance_round(&mut self) -> Vec<Report> {
        self.round += 1;
        self.last_report = self.report.clone();
        self.report.clear();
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
            if (self.is_sunken(s.id) && visible_cells.contains(&s.pos)) {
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
            if (self.is_sunken(s.id)) {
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
        todo!()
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
            views::ShipStatus::Afloat {
                position,
                hull,
                moored,
                ally,
                owned_clues,
            } => true,
            views::ShipStatus::Sunk {
                sunk_round,
                full_strength_clues_at_sinking,
            } => false,
        }
    }

    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        todo!()
    }
}
