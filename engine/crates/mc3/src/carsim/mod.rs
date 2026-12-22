//! Port of the game's car simulation (vehCarSim), from docs/formats/vehicle-physics.md, vehicle-setup.md and
//! vehicle-arcade.md, one module per component. `vehicle::Car` runs it; Rapier holds the bodies and solves the contacts
//! (checklist V-01).
#![allow(dead_code)]

pub mod buoyancy;
pub mod engine;
pub mod transmission;
pub mod tune;
pub mod wheel;
pub mod drivetrain;
pub mod car;
pub mod arcade;
pub mod bike;
pub mod surface;
pub mod damage;
pub mod nitro;
pub mod slipstream;
pub mod carcfg;
pub mod hydraulics;
pub mod airride;
pub mod upgrade;
pub mod stuck;
pub mod zone_handling;
