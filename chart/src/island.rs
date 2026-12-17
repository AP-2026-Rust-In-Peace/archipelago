//use conformance::{Chart, GenError};
use islandtrait::island::{HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, RepairHullResponse};
use shared::{/*IslandId,*/ Round, ShipId};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct SimpleIsland {
    init: IslandInit,
    berth_number: u8,
    berths: BTreeSet<ShipId>,
    visits: BTreeMap<ShipId, Vec<Round>>,
    wait_remaining: BTreeMap<ShipId, Round>,
    received_full_clue: BTreeSet<ShipId>,
    round: Round,
}

impl Island for SimpleIsland {
    fn new(init: IslandInit) -> Self
    where
        Self: Sized,
    {
        SimpleIsland {
            init,
            berth_number: 6,
            berths: BTreeSet::new(),
            visits: BTreeMap::new(),
            wait_remaining: BTreeMap::new(),
            received_full_clue: BTreeSet::new(),
            round: 1,
        }
    }

    fn moor(&mut self, ship: ShipId) {
        //what if moor rejects?
        if self.can_moor(ship) == MoorResponse::Accepted {
            self.berths.insert(ship);
            self.visits.entry(ship).or_default().push(self.round);
            if self.has_more_to_offer(ship) {
                self.wait_remaining.entry(ship).or_insert(5);
            }
        }
    }

    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if self.berths.len() < usize::from(self.berth_number) {
            if self.berths.contains(&ship) {
                MoorResponse::Refused
            } else {
                MoorResponse::Accepted
            }
        } else {
            MoorResponse::NoBerth
        }
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.berths.contains(&ship)
    }

     fn leave_berth(&mut self, ship: ShipId) {
        self.berths.remove(&ship);
        self.wait_remaining.remove(&ship);
    }

     fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.is_moored(ship) {
            return IslandResponse::Refused;
        }

        if !self.has_more_to_offer(ship) {
            return IslandResponse::NothingMore;
        }

        match self.remaining_wait(ship) {
            Some(0) => {
                self.received_full_clue.insert(ship);
                self.wait_remaining.remove(&ship);
                IslandResponse::Respond(self.init.clue)
            }
            Some(n) => IslandResponse::Wait(n),
            None => IslandResponse::NothingMore,
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        self.wait_remaining.get(&ship).copied()
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.received_full_clue.contains(&ship)
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round;
        for &ship in &self.berths {
            if let Some(wait) = self.wait_remaining.get_mut(&ship) {
                *wait = wait.saturating_sub(1);
            }
        }
    }

    fn repair_hull(&mut self, ship: ShipId) -> RepairHullResponse {
        if hull_is_damaged(ship) {
            // An afloat ship has hull >= 1, so at most (hull_strength - 1) points can be missing;
    // Chart caps the final hull at params.hull_strength.
            RepairHullResponse::Accepted(self.init.params.hull_strength.saturating_sub(1))
        } else {
            RepairHullResponse::Refused
        }
    }

    fn ask_history(&mut self, requester: ShipId) -> HistoryResponse {
        let mut meaningful_visits = self.visits.clone();
        meaningful_visits.remove(&requester);

        if trust_to_share_history(self, requester) {
            HistoryResponse::Accepted(meaningful_visits)
        } else {
            HistoryResponse::Refused
        }
    }
}

fn hull_is_damaged(_ship: ShipId) -> bool {
    true
}

fn trust_to_share_history(island: &SimpleIsland, requester: ShipId) -> bool {
    island
        .visits
        .get_key_value(&requester)
        .is_some_and(|visits| (visits.0 == &requester) && (visits.1.len() > 2))
}
