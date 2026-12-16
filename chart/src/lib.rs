#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use crate::state::ShipState;
use ::clues::Clue;
use conformance::{Chart, GenError};
use geometry::{Cell, DefaultMap, Map};
use islandtrait::island::Island;
use messages::harness_prelude::Outcome;
use messages::messages::info_types::Action;
use shared::{IslandId, Params, Round, Seed, ShipId};
use std::collections::BTreeMap;
use views::{Rejection, Report, ShipView, SpectatorView};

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
}

impl GameChart {
    fn ship_state(&self, ship: ShipId) -> Option<&ShipState> {
        self.ships.get(usize::from(ship.0))
    }

    fn afloat_ship_at(&self, cell: Cell) -> Option<ShipId> {
        self.ships.iter().find(|s| !s.is_sunk() && s.pos == cell).map(|s| s.id)
    }

    fn island(&self, id: IslandId) -> Option<&dyn Island> {
        self.islands.get(&id).map(AsRef::as_ref)
    }

    //TODO: remove, hacky
    #[must_use]
    pub fn map_as_default_map(&self) -> &DefaultMap {
        &self.map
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

    fn validate(&self, ship: ShipId, action: &Action) -> Result<Self::ValidatedAction, Rejection> {
        todo!()
    }

    fn apply(&mut self, action: Self::ValidatedAction) {
        todo!()
    }

    fn advance_round(&mut self) -> Vec<Report> {
        todo!()
    }

    fn view_for(&self, ship: ShipId) -> Option<ShipView> {
        todo!()
    }

    fn spectator_view(&self) -> SpectatorView {
        todo!()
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
        self.ship_state(ship_id).is_some_and(ShipState::is_sunk)
    }

    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        todo!()
    }
}
