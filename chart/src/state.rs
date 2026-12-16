use std::collections::BTreeSet;

use crate::generation;
use clues::Clue;
use geometry::Cell;
use shared::{IslandId, Params, Round, ShipId};
use views::ShipStatus;

#[derive(Clone)]
pub(crate) struct ShipState {
    pub(crate) id: ShipId,
    pub(crate) pos: Cell,
    pub(crate) hull: u32,
    pub(crate) clues: BTreeSet<Clue>,
    pub(crate) ally: Option<ShipId>,
    pub(crate) outgoing_proposal: Option<ShipId>,
    pub(crate) moored_at: Option<IslandId>,
    pub(crate) sunk_round: Option<Round>,
    pub(crate) full_clues_when_sunk: Option<u8>,
}

impl ShipState {
    pub(crate) fn new_all(params: &Params) -> [Self; 6] {
        let corners = generation::spawn_corners(params.archipelago_radius);
        let hull = params.hull_strength;

        [
            Self::new(ShipId(0), corners[0], hull),
            Self::new(ShipId(1), corners[1], hull),
            Self::new(ShipId(2), corners[2], hull),
            Self::new(ShipId(3), corners[3], hull),
            Self::new(ShipId(4), corners[4], hull),
            Self::new(ShipId(5), corners[5], hull),
        ]
    }

    pub(crate) fn new(id: ShipId, pos: Cell, hull: u32) -> Self {
        Self {
            id,
            pos,
            hull,
            ally: None,
            outgoing_proposal: None,
            clues: BTreeSet::new(),
            moored_at: None,
            sunk_round: None,
            full_clues_when_sunk: None,
        }
    }

    pub(crate) fn get_ship_status(&self) -> ShipStatus {
        if let Some(sunk_round) = self.sunk_round {
            ShipStatus::Sunk {
                sunk_round,
                full_strength_clues_at_sinking: self.clues.len(), //TODO: filter for full strength.
            }
        } else {
            ShipStatus::Afloat {
                position: self.pos,
                hull: self.hull,
                moored: self.moored_at.is_some(),
                ally: self.ally,
                owned_clues: self.clues.clone(), //? clone acceptable?
            }
        }
    }

    //TODO: reconsider is_sunk
}
