//! Keeping the engine's Dolby Atmos room in step with the project.

use super::EngineSync;
use crate::model::Project;
use prowave_engine::{Command, SpatialCommand};

impl EngineSync {
    pub(super) fn sync_spatial(&mut self, p: &Project) {
        let setup = crate::atmos::setup(p);
        if setup != self.spatial {
            let command = SpatialCommand::Setup(Box::new(setup.clone()));
            if self.send(Command::Spatial(command)) {
                self.spatial = setup;
            }
        }
    }
}
