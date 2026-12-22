//! Every command that retires state hands a return slot back, also when it replaced nothing.

use prowave_engine::{Command, Engine};

#[test]
fn every_first_time_state_command_gives_its_return_slot_back() {
    // More strips than the return queue is long, each taking its first effects and delay: with
    // nothing to replace, the engine must still hand every slot back.
    let mut e = Engine::offline(48_000).unwrap();
    let mut block = [0.0f32; 128];
    for track in 0..100u16 {
        let mut tries = 0;
        while !e.send(Command::SetPdc {
            track,
            pdc: Box::new(prowave_engine::Pdc::new(1, 0)),
        }) {
            e.render_offline(&mut block).unwrap();
            tries += 1;
            assert!(tries < 4, "stuck at strip {track}");
        }
    }
}
