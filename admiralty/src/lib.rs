use chart::GameChart;

use conformance::Chart;
use geometry::Map;
use messages::{harness_prelude::AdmiraltyChannelManager, messages::info_types::Outcome};
use shared::{Params, Seed};

pub struct Admiralty<T: Map + Clone + PartialEq + Send> {
    channel: AdmiraltyChannelManager<T>,
    chart: GameChart,
    outcome: Option<Outcome>,
}

impl<T: Map + Clone + PartialEq + Send> Admiralty<T> {
    #[must_use]
    pub fn new(channel: AdmiraltyChannelManager<T>, params: Params) -> Self {
        Self {
            channel,
            chart: GameChart::generate(Seed::default(), &params).expect("Remove this in the future"),
            outcome: None,
        }
    }

    pub fn run(&self) {
        self.send_welcomes();
        while self.outcome.is_none() {
            self.send_round_open();
            self.collect_round_responses();
            self.send_round_results();
        }
        self.send_outcome();
        //self.close();
    }

    fn send_all(&self) {
        todo!()
    }

    fn receive_all(&self) {
        todo!()
    }

    fn send_welcomes(&self) {
        todo!()
    }

    fn send_round_open(&self) {
        todo!()
    }

    fn collect_round_responses(&self) {
        todo!()
    }

    fn send_round_results(&self) {
        todo!()
    }

    fn send_outcome(&self) {
        todo!()
    }
}
