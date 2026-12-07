//! World Building, Parametric Geometry, Declarative Recipes, World Partition Streaming,
//! Splines, PCG, Level Volumes, Terrain, NavMesh & Demonstration Labs.

pub mod blockout;
pub mod environment;
pub mod geo_lidar;
pub mod geometry_core;
pub mod geospatial_lidar;
pub mod lab_scenes;
pub mod navmesh;
pub mod optimization;
pub mod parametric;
pub mod pcg;
pub mod procedural_graph;
pub mod recipe_builder;
pub mod spline;
pub mod streaming;
pub mod terrain;
pub mod time_climate;
pub mod visual_labs;
pub mod volumes;
pub mod world_generators;
#[cfg(test)]
mod tests_acceptance;
#[cfg(test)]
mod tests_deep_audit;
