//! Core library for DriveFlow.
//!
//! The binaries are thin wrappers around this library: the GUI (`mdcw`) and
//! the console entry point (`mdc`) drive the same copy/verify/recycle pipeline.

pub mod app;
pub mod cli;
pub mod config;
pub mod drives;
pub mod engine;
pub mod equal;
pub mod gui;
pub mod hash;
pub mod pathutil;
pub mod recycle;
pub mod shortcuts;
pub mod theme;
pub mod verify;
