
use super::*;

#[test]
fn the_remote_is_off_until_turned_on_and_off_again_stops_it() {
    let waker = Waker::default();
    let mut p = Project::demo();
    let mut remote = Remote {
        bind: Some(Ipv4Addr::LOCALHOST.into()),
        ..Remote::default()
    };
    tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
    assert!(remote.server.is_none(), "off by default");
    remote.on = true;
    tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
    let server = remote.server.as_ref().unwrap();
    assert!(server.addr().ip().is_loopback());
    assert_eq!(server.code().len(), 6);
    let addr = server.addr();
    remote.on = false;
    tick(&waker, 0.0, &mut p, &mut remote, &Meters::default());
    assert!(remote.server.is_none());
    std::thread::sleep(Duration::from_millis(100));
    assert!(std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
}
