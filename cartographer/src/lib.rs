use messages::harness_prelude::{CartographerChannelManager, CartographerMessageManager};
use topcoat::{
    Result,
    context::{Cx, context},
    router::{module_router, page},
    view::{View, view},
};

#[derive(Clone)]
pub struct AdmiraltyResponse(pub String);

pub struct Cartographer {
    channel: CartographerChannelManager,
}

impl Cartographer {
    #[must_use]
    pub fn new(channel: CartographerChannelManager) -> Self {
        Self { channel }
    }

    /// # Panics
    pub async fn run(&self) {
        let response = self.channel.wait_receive_from_admiralty();
        let formatted = format!("{response:?}");

        let router = module_router!().with(AdmiraltyResponse(formatted)).build();

        topcoat::start(router).await.unwrap();
    }
}

#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    let AdmiraltyResponse(latest) = context::<AdmiraltyResponse>(cx);

    Ok(view! {
        <!DOCTYPE html>
        <html>
            <body>
                <p>(latest)</p>
            </body>
        </html>
    })
}
