//! Kubernetes resource dependency analysis.
//!
//! The engine accepts resources from callers and performs no I/O.

#![forbid(unsafe_code)]

pub mod access;
pub mod custom;
pub mod gateway;
mod graph;
pub mod network;
pub mod network_policy;
pub mod storage;
pub mod workload;

pub use graph::{DependencyGraph, Effect, ImpactSummary, Kind, Link, ResourceId};
