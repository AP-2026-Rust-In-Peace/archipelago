use std::thread;

//use discovery::TrainedShip;
use geometry::{DefaultMap, Map};
use messages::harness_prelude::*;

use admiralty::Admiralty;
use cartographer::Cartographer;
use shared::{Params, ShipId, TurnMode};
use shiptrait::ship_trait::ShipTrait;

struct DummyShip<T: Map + Clone + PartialEq + Send> {
    channel: ShipChannelManager<T>,
    ship_id: Option<ShipId>,
}

#[allow(unused)]
impl<T: Map + Clone + PartialEq + Send> ShipTrait<T> for DummyShip<T> {
    fn new(channel: ShipChannelManager<T>) -> Self {
        DummyShip { channel, ship_id: None }
    }

    fn run(&mut self) {
        loop {
            match self.channel.receive_from_admiralty() {
                CommsOutcome::Success(msg) => {
                    println!("{:?}: received msg.", self.ship_id);
                    if let Some(msg) = msg {
                        match msg {
                            AdmiraltyToShip::Welcome {
                                ship,
                                roster,
                                params,
                                map,
                                weather_seed,
                            } => {
                                self.ship_id = Some(ship);
                            }
                            AdmiraltyToShip::RoundOpen {
                                round,
                                deadline_ms,
                                view,
                                token,
                            } => {
                                self.channel.send_to_admiralty(ShipToAdmiralty::Submit {
                                    round,
                                    token,
                                    action: Action::Hold,
                                    outbox: Vec::new(),
                                });
                                println!("{:?}: sent response.", self.ship_id);
                            }
                            AdmiraltyToShip::RoundResult {
                                round,
                                events,
                                inbox,
                                rejected,
                            } => {}
                            AdmiraltyToShip::GameOver { round, reason, outcome } => break,
                        }
                    }
                }
                _ => println!("Ship reciving error on comms"),
            }
        }
    }
}

#[cfg(not(feature = "headless"))]
#[tokio::main]
async fn main() {
    let (admiralty_channel, ships_channels, cartographer_channel) = generate_all_channel_managers::<DefaultMap>(10);

    for (_, ship_channel) in ships_channels {
        thread::spawn(|| DummyShip::new(ship_channel).run());
    }

    thread::spawn(|| Admiralty::new(admiralty_channel, Params::default(), TurnMode::Simultaneous).run());

    Cartographer::new(cartographer_channel).run().await;
}

#[cfg(feature = "headless")]
fn main() {
    let (admiralty_channel, ships_channels, _cartographer_channel) = generate_all_channel_managers::<DefaultMap>(10);

    for (_, ship_channel) in ships_channels {
        thread::spawn(|| TrainedShip::new(ship_channel).run());
    }

    thread::spawn(|| Admiralty::new(admiralty_channel, Params::default(), TurnMode::Simultaneous).run());
}
