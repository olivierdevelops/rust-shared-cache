//! Global compilation caching and content deduplication for Cargo.
//!
//! Milestone 1 (v0.1) ships the **artifact observer**: it runs a real Cargo
//! build, hashes what that build produced, and reports how much of the content
//! is duplicated — without changing the build in any way. The measurement it
//! produces is what decides whether the caching layers are worth building.

pub mod domain;
pub mod features;
pub mod infra;
pub mod io;
pub mod orchestrator;
