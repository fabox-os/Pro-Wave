//! The audio worklet's entry points, called by `web/worklet.js`. Audio and state are read by
//! JavaScript straight from this module's memory, so a block costs no allocation there.
use super::player::Player;
use eframe::wasm_bindgen::{self, prelude::*};
use std::sync::Arc;

fn error(text: String) -> JsValue {
    JsValue::from_str(&text)
}

#[wasm_bindgen]
pub struct WorkletEngine {
    player: Player,
}

#[wasm_bindgen]
impl WorkletEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: f32) -> Result<WorkletEngine, JsValue> {
        prowave_document::host::skip_overviews();
        std::panic::set_hook(Box::new(|info| {
            prowave_wasm::host::log_error(&info.to_string());
        }));
        let player = Player::new(sample_rate as u32).map_err(error)?;
        Ok(Self { player })
    }

    pub fn message(&mut self, json: &str) -> Result<(), JsValue> {
        self.player.handle(json).map_err(error)
    }

    pub fn media(&mut self, path: &str, bytes: Vec<u8>) {
        prowave_engine::memfs::insert(path, Arc::<[u8]>::from(bytes));
    }

    pub fn render(&mut self) {
        self.player.render();
    }

    pub fn left(&self) -> *const f32 {
        self.player.left.as_ptr()
    }

    pub fn right(&self) -> *const f32 {
        self.player.right.as_ptr()
    }

    pub fn state(&self) -> *const f64 {
        self.player.state.as_ptr()
    }
}
