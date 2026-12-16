//! bek-host's `host-api`: logging, the clock, other apps, frames, the app's
//! store, pictures, the network, and the phone's language and time zone.
//!
//! The immediate-mode `ui-*` widgets are from before pages had elements;
//! the phone draws pages only, so they draw nothing here.

use std::time::Duration;

use render::Bitmap;

use crate::bindings::bek::host::host_api::{AppDetails, AppEntry, Host, HttpRequest, HttpResponse};
use crate::net;
use crate::state::AppState;

/// The most a log line may be; longer ones are cut.
const MAX_LOG: usize = 4096;

impl Host for AppState {
    fn log(&mut self, message: String) -> wasmtime::Result<()> {
        let mut message = message;
        message.truncate(message.floor_char_boundary(MAX_LOG));
        self.requests.logs.push(message);
        Ok(())
    }

    fn now_millis(&mut self) -> wasmtime::Result<i64> {
        Ok(AppState::now_millis(self))
    }

    fn list_apps(&mut self) -> wasmtime::Result<Vec<AppEntry>> {
        let entries = self.context.catalog.iter().map(|app| AppEntry {
            name: app.name.clone(),
            source: app.source.clone(),
            description: app.description.clone(),
        });
        Ok(entries.collect())
    }

    fn open_app(&mut self, source: String) -> wasmtime::Result<()> {
        self.requests.open = Some(source);
        self.requests.open_argument = None;
        Ok(())
    }

    fn request_frame(&mut self, after_ms: u32) -> wasmtime::Result<()> {
        self.frame_after(Duration::from_millis(u64::from(after_ms)));
        Ok(())
    }

    fn storage_get(&mut self, key: String) -> wasmtime::Result<Option<String>> {
        Ok(self.storage.get(&key))
    }

    fn storage_set(&mut self, key: String, value: String) -> wasmtime::Result<Result<(), String>> {
        Ok(self.storage.set(&key, &value))
    }

    fn storage_remove(&mut self, key: String) -> wasmtime::Result<()> {
        self.storage.remove(&key);
        Ok(())
    }

    fn storage_keys(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(self.storage.keys())
    }

    fn image_load(&mut self, bytes: Vec<u8>) -> wasmtime::Result<Result<u32, String>> {
        Ok(decode(&bytes).map(|bitmap| self.images.insert(bitmap)))
    }

    fn fetch(&mut self, request: HttpRequest) -> wasmtime::Result<Result<u32, String>> {
        let HttpRequest { method, url, headers, body } = request;
        Ok(self.fetches.fetch(net::Request { method, url, headers, body }))
    }

    fn fetch_poll(
        &mut self,
        request: u32,
    ) -> wasmtime::Result<Option<Result<HttpResponse, String>>> {
        let answer = self.fetches.poll(request);
        Ok(answer.map(|answer| {
            answer.map(|net::Response { status, headers, body }| HttpResponse {
                status,
                headers,
                body,
            })
        }))
    }

    fn locale(&mut self) -> wasmtime::Result<String> {
        Ok(self.context.locale.clone())
    }

    fn time_zone(&mut self) -> wasmtime::Result<String> {
        Ok(self.context.time_zone.clone())
    }

    fn utc_offset(&mut self) -> wasmtime::Result<i32> {
        Ok(self.context.utc_offset)
    }

    fn app_info(&mut self, source: String) -> wasmtime::Result<AppDetails> {
        let app = self.context.catalog.iter().find(|app| app.source == source);
        Ok(AppDetails {
            version: app.map(|app| app.version.clone()).unwrap_or_default(),
            publisher: app.map(|app| app.publisher.clone()).unwrap_or_default(),
        })
    }

    fn ui_label(&mut self, _text: String) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_button(&mut self, _text: String) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn ui_text_edit(&mut self, text: String) -> wasmtime::Result<String> {
        Ok(text)
    }

    fn ui_heading(&mut self, _text: String, _level: u8) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_search_field(&mut self, text: String, _placeholder: String) -> wasmtime::Result<String> {
        Ok(text)
    }

    fn ui_tile(&mut self, _title: String, _subtitle: String) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn ui_begin(&mut self, _kind: String) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_end(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_checkbox(&mut self, _text: String, checked: bool) -> wasmtime::Result<bool> {
        Ok(checked)
    }

    fn ui_choice(&mut self, _options: Vec<String>, selected: u32) -> wasmtime::Result<u32> {
        Ok(selected)
    }

    fn ui_separator(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_progress(&mut self, _fraction: f32) -> wasmtime::Result<()> {
        Ok(())
    }

    fn ui_submitted(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn ui_image(&mut self, _handle: u32) -> wasmtime::Result<()> {
        Ok(())
    }
}

/// A PNG or JPEG decoded into a picture.
fn decode(bytes: &[u8]) -> Result<Bitmap, String> {
    bitmap(image::load_from_memory(bytes).map_err(|error| error.to_string())?.into_rgba8())
}

/// `image` as a picture a page draws.
pub(crate) fn bitmap(image: image::RgbaImage) -> Result<Bitmap, String> {
    let (width, height) = image.dimensions();
    Bitmap::from_rgba(width, height, image.into_raw()).ok_or_else(|| "an empty picture".to_owned())
}
