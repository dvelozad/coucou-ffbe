//! The `#[tauri::command]` attribute, as a no-op.
//!
//! In the real crate it generates an IPC wrapper and rewrites the signature so
//! the function is callable from the webview. Headless there is no IPC: the
//! function is left exactly as written, so it stays a plain Rust function and
//! its tests (which call it directly) see the same body.
//!
//! This is a behaviour change worth naming: a `#[tauri::command] fn` whose
//! arguments the macro would inject (`State<T>`, `AppHandle`, `WebviewWindow`)
//! is here an ordinary function that needs those values passed by hand. Upstream
//! tests never call them, so nothing in this spike depends on the difference.

use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn command(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}
