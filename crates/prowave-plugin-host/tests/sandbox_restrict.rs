//! What a plug-in's process may and may not do by default: it starts no program, and on Linux
//! signals nobody else; the network and the user's files stay open to it, as licence checks and
//! preset folders need them. The test plug-in tries each of these from inside its process.
#![cfg(any(unix, windows))]

mod common;

#[test]
fn a_plug_ins_process_may_not_start_programs() {
    common::set_the_bait();
    let Some(loaded) = common::load_gain() else {
        return;
    };
    let instance = loaded.expect("the process starts");
    assert!(instance.restricted(), "the process restricted itself");
    let reach = common::reach(&instance);
    println!("{}: {reach:?}", std::env::consts::OS);
    assert!(!instance.crashed(), "{reach:?}");
    // Wine takes the job's one-process limit and does not enforce it: only Windows can show it.
    if !common::under_wine() {
        assert_eq!(reach.started_a_program, -1.0, "no new program: {reach:?}");
    }
    assert_eq!(reach.local_socket, 1.0, "local sockets: {reach:?}");
    assert_eq!(reach.connected, 1.0, "the network by default: {reach:?}");
    assert_eq!(reach.read_a_file, 1.0, "the user's files: {reach:?}");
    assert_eq!(reach.wrote_a_file, 1.0, "the user's files: {reach:?}");
    if cfg!(target_os = "linux") {
        assert_eq!(reach.signalled_the_host, -1.0, "no signals: {reach:?}");
    }
    if cfg!(windows) {
        assert_eq!(
            reach.in_app_container, -1.0,
            "no container by default: {reach:?}"
        );
    }
}
