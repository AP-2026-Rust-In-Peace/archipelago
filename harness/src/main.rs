use std::thread;

use discovery::TrainedShip;
use geometry::DefaultMap;
use messages::harness_prelude::*;

use admiralty::Admiralty;
use shared::{Params, TurnMode};
use shiptrait::ship_trait::ShipTrait;

fn main() {
    let (admiralty_channel, ships_channels, _cartographer_channel) = generate_all_channel_managers::<DefaultMap>(10);

    for (_, ship_channel) in ships_channels {
        thread::spawn(|| TrainedShip::new(ship_channel).run());
    }

    thread::spawn(|| Admiralty::new(admiralty_channel, Params::default(), TurnMode::Simultaneous).run());
}
