//! Keeping the engine's Dolby Atmos room in step with the project.
use super::EngineSync;
pub use crate::model::Project;
use prowave_engine::Command;
use prowave_engine::SpatialCommand;

impl EngineSync {
    pub fn sync_spatial(&mut self, p: &Project) {
        let setup = crate::atmos::setup(p);
        if setup != self.spatial {
            let command = SpatialCommand::Setup(Box::new(setup.clone()));
            if self.send(Command::Spatial(command)) {
                self.spatial = setup;
            }
        }
    }
}
