use std::{thread, time::Duration};

use chart::GameChart;

use conformance::Chart;
use geometry::DefaultMap;
use messages::{harness_prelude::*, messages::info_types::Outcome};
use shared::{Params, Seed, ShipId, TurnMode, TurnToken};
use views::{Event, Rejection, Report};

type MapType = DefaultMap;

pub struct Admiralty {
    channel: AdmiraltyChannelManager<MapType>,
    chart: GameChart,
    outcome: Option<Outcome>,
    turn_mode: TurnMode,
    last_turn_token: u64,
}

fn wait(half_secs: u64) -> Result<String, String> {
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(half_secs * 500));
        "ready".to_string()
    });

    handle.join().map_err(|_| "worker thread panicked".to_string())
}

//TODO: encode Conflic Order (protocol 13.2)
//TODO: use turn_mode (now assumed as TurnMode::Simultaneus)
impl Admiralty {
    #[must_use]
    /// # Panics
    pub fn new(channel: AdmiraltyChannelManager<MapType>, params: Params, turn_mode: TurnMode) -> Self {
        Self {
            channel,
            chart: GameChart::generate(Seed::default(), &params).expect("Remove this in the future"),
            outcome: None,
            turn_mode,
            last_turn_token: 0,
        }
    }

    pub fn run(&mut self) {
        println!("Admiralty: Sending Welcomes");
        self.send_welcomes();
        println!("Admiralty: Sent Welcomes");
        while self.outcome.is_none() && (self.chart.round() + 1) <= self.chart.params().round_cap {
            let _ = wait(2);
            println!("Admiralty: {} Sending Round Open", self.chart.round());
            self.send_round_open();
            println!("Admiralty: {} Sent Round Open", self.chart.round());
            println!("Admiralty: {} Collecting Round Responses", self.chart.round());
            let responses = self.collect_round_responses();
            println!("Admiralty: {} Collected Round Responses", self.chart.round());
            println!("Admiralty: {} Processing Round", self.chart.round());
            let results = self.process_round(&responses);
            println!("Admiralty: {} Processed Round", self.chart.round());
            println!("Admiralty: {} Applying Round", self.chart.round());
            let report = self.apply_round();
            println!("Admiralty: {} Applied Round", self.chart.round());
            println!("Admiralty: {} Sending Round Results", self.chart.round());
            self.send_round_results(&report, &results);
            println!("Admiralty: {} Sent Round Results", self.chart.round());
            println!("Admiralty: {} Updating Cartographer", self.chart.round());
            self.update_chartographer(&report);
            println!("Admiralty: {} Updated Cartographer", self.chart.round());
        }
        println!("Admiralty: Sending Outcome");
        self.send_outcome(self.chart.round() == self.chart.params().round_cap);
        println!("Admiralty: Sent Outcome");
        //? self.close(); // self.cleanup();
    }

    fn send_to_ship(&mut self, ship_id: ShipId, message: AdmiraltyToShip<MapType>) {
        println!("Admiralty: sent message to {ship_id:?}");
        match self.channel.send_to_ship(ship_id, message) {
            CommsOutcome::Success(_) => {}
            CommsOutcome::Full => println!("ADM->SHP FULL, message could not be sent."),
            CommsOutcome::TimeOut => println!("ADM->SHP TIMEOUT, message could not be sent."),
            CommsOutcome::NonExistent => println!("ADM->SHP NONEXISTENT, message could not be sent."),
        }
    }

    fn send_welcomes(&mut self) {
        for ship_id in ShipId::ALL {
            self.send_to_ship(
                ship_id,
                AdmiraltyToShip::Welcome {
                    ship: ship_id,
                    roster: ShipId::ALL.to_vec(),
                    params: self.chart.params(),
                    map: self.chart.map_as_default_map().clone(),
                    weather_seed: self.chart.weather_seed(),
                },
            );
        }
    }

    fn receive_from_ship(&mut self, ship_id: ShipId) -> Option<ShipToAdmiralty> {
        match self.channel.receive_from_ship(ship_id) {
            CommsOutcome::Full => {
                println!("SHP->ADM TIMEOUT, message could not be sent.");
                None
            }
            CommsOutcome::TimeOut | CommsOutcome::NonExistent => None, //? should ship be instantly removed in Timeout?
            CommsOutcome::Success(msg) => match msg {
                None => {
                    println!("ADM->CHT SUCCESS, but message is None.");
                    None
                }
                Some(msg) => {
                    println!("Admiralty: msg received from {ship_id:?}");
                    Some(msg)
                }
            },
        }
    }

    fn send_round_open(&mut self) {
        //TODO: should drain ship channels.

        for ship_id in ShipId::ALL {
            if !self.chart.is_sunken(ship_id) //? maybe overkill?
                && let Some(ship_view) = self.chart.view_for(ship_id)
            {
                let turn_token = self.next_turn_token();
                self.send_to_ship(
                    ship_id,
                    AdmiraltyToShip::RoundOpen {
                        round: self.chart.round(),
                        deadline_ms: self.chart.params().round_deadline_ms,
                        view: ship_view,
                        token: turn_token, //TODO: should be better
                    },
                );
            }
        }
    }

    fn next_turn_token(&mut self) -> TurnToken {
        self.last_turn_token += 1;
        TurnToken::new(self.last_turn_token)
    }

    fn collect_round_responses(&mut self) -> Vec<(ShipId, Option<ShipToAdmiralty>, Vec<Delivered>)> {
        let mut letters: Vec<(ShipId, Letter)> = Vec::new();
        let mut responses = ShipId::ALL
            .map(|ship_id| {
                let response = self.receive_from_ship(ship_id);
                if let Some(response) = response.clone() {
                    //? is clone needed?
                    match response.clone() {
                        //? is clone needed?
                        ShipToAdmiralty::Submit {
                            round: _,
                            token: _,
                            action: _,
                            outbox,
                        } => {
                            let mut mapped_outboxes: Vec<(ShipId, Letter)> =
                                outbox.into_iter().map(|l| (ship_id, l)).collect();
                            letters.append(&mut mapped_outboxes);
                        } //? is clone needed?
                    }
                }
                (ship_id, response, Vec::new())
            })
            .to_vec();

        for response in &mut responses {
            for letter in &letters {
                if letter.1.to == response.0 {
                    response.2.push(Delivered {
                        round: self.chart.round(),
                        from: letter.0,
                        clues: letter.1.clues.clone(),
                        text: letter.1.text.clone(),
                    });
                }
            }
        }

        responses
    }

    fn process_round(
        &mut self,
        responses: &[(ShipId, Option<ShipToAdmiralty>, Vec<Delivered>)],
    ) -> Vec<(ShipId, Option<Rejection>, Vec<Delivered>)> {
        responses
            .iter()
            .fold(Vec::new(), |mut acc, (ship_id, response, letters)| {
                if let Some(response) = response {
                    match response.clone() {
                        //? could move check_letters call
                        ShipToAdmiralty::Submit {
                            round,
                            token: _, //TODO: should be checked
                            action,
                            outbox: _,
                        } => {
                            if round != self.chart.round() {
                                return acc;
                            }

                            if response.check_letters().is_err() {
                                //TODO do smth with rejection
                                acc.push((*ship_id, Some(Rejection::MailRefused), letters.clone()));
                                return acc;
                            }

                            match self.chart.validate(*ship_id, &action) {
                                Err(rejection) => {
                                    acc.push((*ship_id, Some(rejection), letters.clone()));
                                    return acc;
                                }
                                Ok(validated) => {
                                    self.chart.apply(validated);
                                    acc.push((*ship_id, None, letters.clone()));
                                    return acc;
                                }
                            }
                        }
                    }
                }
                acc
            })
    }

    fn apply_round(&mut self) -> Vec<Report> {
        self.chart.advance_round()
    }

    fn send_round_results(&mut self, report: &[Report], results: &[(ShipId, Option<Rejection>, Vec<Delivered>)]) {
        let events_for_ship = |ship_id| {
            report
                .iter()
                .filter(move |report| report.to.contains(ship_id))
                .map(|report| report.event.clone())
                .collect::<Vec<Event>>()
        };

        for (ship_id, rejection, letters) in results {
            if self.chart.is_sunken(*ship_id) {
                self.send_game_over(*ship_id);
            } else {
                self.channel.send_to_ship(
                    *ship_id,
                    AdmiraltyToShip::RoundResult {
                        round: self.chart.round() - 1,
                        events: events_for_ship(ship_id),
                        inbox: letters.clone(),
                        rejected: *rejection,
                    },
                );
            }
        }
    }

    fn send_game_over(&mut self, ship_id: ShipId) {
        self.send_to_ship(
            ship_id,
            AdmiraltyToShip::GameOver {
                round: self.chart.round() - 1, //? i think?
                reason: EndReason::Sunk,
                outcome: None, //? should always be none i think?
            },
        );
    }

    fn send_outcome(&mut self, is_round_cap: bool) {
        for ship_id in ShipId::ALL {
            self.send_to_ship(
                ship_id,
                AdmiraltyToShip::GameOver {
                    round: self.chart.round(),
                    reason: if is_round_cap {
                        EndReason::RoundCap
                    } else {
                        EndReason::Declared
                    },
                    outcome: self.outcome.clone(),
                },
            );
        }
    }

    fn update_chartographer(&mut self, report: &[Report]) {
        self.channel.send_to_cartographer(AdmiraltyToCartographer::State {
            round: self.chart.round(),
            state: self.chart.spectator_view(),
            events: report.iter().map(|r| r.event.clone()).collect(),
            mode: self.turn_mode,
            letters: Vec::new(), //TODO: implement
        });
    }
}
