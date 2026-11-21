#![forbid(unsafe_code)]
mod calls;
mod defence;
mod efficiency;
mod enemy_yaku;
mod model;
mod placement;
mod policy;
mod riichi;
mod scoring;
mod strategy;
mod tiles;

#[cfg(test)]
mod reference_tests;

pub use model::*;
pub use policy::decide;

pub fn decide_json(input: &str) -> Result<String, BotError> {
  let request: Request = serde_json::from_str(input).map_err(|e| BotError(e.to_string()))?;
  serde_json::to_string(&decide(&request)?).map_err(|e| BotError(e.to_string()))
}

#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
mod wasm {
  use super::*;
  use serde::Serialize;
  use wasm_bindgen::prelude::*;
  #[wasm_bindgen(js_name=decide)]
  pub fn decide_wasm(input: JsValue) -> Result<JsValue, JsValue> {
    let request: Request =
      serde_wasm_bindgen::from_value(input).map_err(|e| js_sys::Error::new(&e.to_string()))?;
    let decision = decide(&request).map_err(|e| js_sys::Error::new(&e.to_string()))?;
    decision
      .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
      .map_err(|e| js_sys::Error::new(&e.to_string()).into())
  }
  #[wasm_bindgen(js_name=decideJson)]
  pub fn decide_json_wasm(input: &str) -> Result<String, JsValue> {
    decide_json(input).map_err(|e| js_sys::Error::new(&e.to_string()).into())
  }
}
