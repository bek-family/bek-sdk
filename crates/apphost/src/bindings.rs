//! The phone world's WIT (this crate's `wit/`) as Rust: a `Host` trait for each
//! interface an app may call, and the world it is instantiated as. Every
//! import may trap, so that a host function can stop an app that overspends
//! what it was given.

wasmtime::component::bindgen!({
    world: "bek:phone/phone-app",
    path: "wit",
    imports: { default: trappable },
});
