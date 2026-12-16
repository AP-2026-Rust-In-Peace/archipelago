use std::thread;

use geometry::DefaultMap;
use messages::harness_prelude::*;

use admiralty::Admiralty;
use shared::{Params, TurnMode};

fn main() {
    let (admiralty_channel, _ships_channels, _cartographer_channel) = generate_all_channel_managers::<DefaultMap>(10);

    thread::spawn(|| Admiralty::new(admiralty_channel, Params::default(), TurnMode::Simultaneous).run());
}
