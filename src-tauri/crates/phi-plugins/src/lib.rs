//! Built-in plugin implementations (the official distribution baseline).

#[cfg(any(target_os = "android", test))]
mod android_runtime;
pub mod approver;
pub mod artifact;
pub mod assets;
pub mod auxiliary;
pub mod context;
pub mod decision;
pub mod image;
pub mod json_store;
pub mod loop_plugin;
pub mod memory;
pub mod model_catalog;
pub mod model_gateway;
pub mod model_protocol;
pub mod plugin_system;
pub mod policy;
pub mod provider_store;
pub mod sandbox;
pub mod session;
pub mod store;
pub mod subagent;
pub mod tools;
