//! Kubernetes resource dependency analysis.
//!
//! The engine accepts resources from callers and performs no I/O.

#![forbid(unsafe_code)]

pub mod access;
mod graph;
pub mod network;
pub mod network_policy;
pub mod storage;
pub mod workload;

pub use graph::{DependencyGraph, Effect, Kind, Link, ResourceId};
