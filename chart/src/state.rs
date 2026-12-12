use crate::generation;
use clues::Clue;
use geometry::Cell;
use shared::{IslandId, Params, Round, ShipId};

pub(crate) struct ShipState {
    pub(crate) id: ShipId,
    pub(crate) pos: Cell,
    pub(crate) hull: u32,
    pub(crate) clues: Vec<Clue>,
    pub(crate) ally: Option<ShipId>,
    pub(crate) outgoing_proposal: Option<ShipId>,
    pub(crate) moored_at: Option<IslandId>,
    pub(crate) sunk_round: Option<Round>,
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
            clues: Vec::new(),
            moored_at: None,
            sunk_round: None,
        }
    }

    pub(crate) const fn is_sunk(&self) -> bool {
        self.sunk_round.is_some()
    }
}
