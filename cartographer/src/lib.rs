use std::sync::{Arc, RwLock};
use std::thread;

use messages::harness_prelude::{CartographerChannelManager, CartographerMessageManager};
use topcoat::{
    Result,
    context::{Cx, context},
    router::{module_router, page},
    view::{View, view},
};

#[derive(Clone)]
pub struct AdmiraltyResponse(pub Arc<RwLock<String>>);

pub struct Cartographer {
    channel: CartographerChannelManager,
}

impl Cartographer {
    #[must_use]
    pub fn new(channel: CartographerChannelManager) -> Self {
        Self { channel }
    }

    /// # Panics
    pub async fn run(mut self) {
        let shared = Arc::new(RwLock::new(String::from("Waiting for Admiralty...")));
        let writer = Arc::clone(&shared);
        let channel = self.channel;

        thread::Builder::new()
            .name("cartographer-rx".into())
            .spawn(move || {
                loop {
                    let response = channel.wait_receive_from_admiralty();
                    let formatted = format!("{response:?}");
                    if let Ok(mut guard) = writer.write() {
                        *guard = formatted;
                    }
                }
            })
            .unwrap();

        let router = module_router!().with(AdmiraltyResponse(shared)).build();

        topcoat::start(router).await.unwrap();
    }
}

#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    let AdmiraltyResponse(shared) = context::<AdmiraltyResponse>(cx);
    let latest = shared.read().map_or_else(|_| String::new(), |guard| guard.clone());

    Ok(view! {
        <!DOCTYPE html>
        <html>
            <body>
                <p>(latest)</p>
            </body>
        </html>
    })
}
