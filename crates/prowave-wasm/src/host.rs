//! Bindings of `js/host.js`: the audio worklet, the browser's storage and the page.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/js/host.js")]
extern "C" {
    /// Whether this instance runs in a page (and not in the audio worklet).
    #[wasm_bindgen(js_name = hasWindow)]
    pub fn has_window() -> bool;
    /// Writes to the console.
    #[wasm_bindgen(js_name = logError)]
    pub fn log_error(text: &str);
    /// The canvas the interface draws in.
    #[wasm_bindgen(js_name = canvasElement)]
    pub fn canvas_element() -> JsValue;
    /// Takes the "loading" notice away.
    #[wasm_bindgen(js_name = pageReady)]
    pub fn page_ready();
    /// Starts the audio worklet, whose state is `state_length` `f64` values.
    #[wasm_bindgen(js_name = audioStart)]
    pub fn audio_start(state_length: u32);
    /// Sends the worklet a message.
    #[wasm_bindgen(js_name = audioSend)]
    pub fn audio_send(json: &str);
    /// Sends the worklet a media file to hold under `path`.
    #[wasm_bindgen(js_name = audioSendMedia)]
    pub fn audio_send_media(path: &str, bytes: &[u8]);
    /// The worklet's latest state, if it has reported any.
    #[wasm_bindgen(js_name = audioState)]
    pub fn audio_state() -> Option<Vec<f64>>;
    /// Whether sound is coming out (browsers wait for a click or a key).
    #[wasm_bindgen(js_name = audioRunning)]
    pub fn audio_running() -> bool;
    /// What went wrong with the audio, or an empty string.
    #[wasm_bindgen(js_name = audioError)]
    pub fn audio_error() -> String;
    /// Writes a file in the browser's storage (OPFS), replacing it only when complete.
    #[wasm_bindgen(js_name = storageWrite, catch)]
    pub async fn storage_write(name: &str, bytes: &[u8]) -> Result<(), JsValue>;
    /// Reads a stored file as a `Uint8Array`.
    #[wasm_bindgen(js_name = storageRead, catch)]
    pub async fn storage_read(name: &str) -> Result<JsValue, JsValue>;
    /// The stored files' names, one per line.
    #[wasm_bindgen(js_name = storageList, catch)]
    pub async fn storage_list() -> Result<JsValue, JsValue>;
    /// A setting from the page's local storage.
    #[wasm_bindgen(js_name = settingRead)]
    pub fn setting_read(key: &str) -> Option<String>;
    /// Keeps a setting in the page's local storage.
    #[wasm_bindgen(js_name = settingWrite, catch)]
    pub fn setting_write(key: &str, value: &str) -> Result<(), JsValue>;
    /// Shows the browser's file picker for the extensions in `accept` (".mid,.wav") and
    /// resolves with the chosen files as an array of `[name, Uint8Array]`.
    #[wasm_bindgen(js_name = pickFiles, catch)]
    pub async fn pick_files(accept: &str) -> Result<JsValue, JsValue>;
    /// Hands the user a file to keep.
    #[wasm_bindgen(js_name = downloadFile)]
    pub fn download_file(name: &str, bytes: &[u8]);
    /// Whether leaving the page should ask first.
    #[wasm_bindgen(js_name = setUnsaved)]
    pub fn set_unsaved(unsaved: bool);
}
