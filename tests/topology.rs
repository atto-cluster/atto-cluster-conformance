fn credentials() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    use rcgen::*;
    let mut p = CertificateParams::default();
    p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let root = KeyPair::generate().unwrap();
    let ca = p.self_signed(&root).unwrap();
    let leaf = |name: &str| {
        let k = KeyPair::generate().unwrap();
        let mut p = CertificateParams::new(vec![name.to_string()]).unwrap();
        p.distinguished_name.push(DnType::CommonName, name);
        let cert = p.signed_by(&k, &ca, &root).unwrap();
        (cert.der().to_vec(), k.serialize_der())
    };
    let (s, sk) = leaf("localhost");
    let (c, ck) = leaf("client.local");
    (ca.der().to_vec(), s, sk, c, ck)
}

use atto_deploy::launch;
use atto_wire::{Frame, Kind};
use std::{
    fs,
    io::{Read, Write},
};
fn send(io: &mut (impl Read + Write), epoch: u64, id: u64, value: u64, expected: Kind) {
    let mut f = Frame {
        kind: Kind::Send,
        schema: 1,
        actor: 3,
        sender: 2,
        epoch,
        incarnation: epoch + 10,
        correlation: id,
        payload: value.to_be_bytes().to_vec(),
    };
    f.write(&mut *io).unwrap();
    f.kind = expected;
    f.payload.clear();
    assert_eq!(Frame::read(io).unwrap(), f);
}
#[test]
fn live_delivery_and_fencing() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let (ca, s, sk, c, ck) = credentials();
    for (name, b) in [
        ("ca", &ca),
        ("server", &s),
        ("key", &sk),
        ("allowed", &c),
        ("client", &c),
        ("client-key", &ck),
    ] {
        fs::write(dir.join(format!("{name}.der")), b).unwrap();
    }
    let connect = |addr| {
        atto_transport::connect(addr, "localhost".into(), ca.clone(), c.clone(), ck.clone())
            .unwrap()
    };
    let owner = launch(dir, ["owner", "1", "11", "counter.db"]);
    let relay = || launch(dir, ["relay", &owner.1.to_string(), "localhost", "."]);
    let a = relay();
    let b = relay();
    let mut direct = connect(owner.1);
    let mut first = connect(a.1);
    let mut second = connect(b.1);
    send(&mut direct, 1, 1, 1, Kind::Processed);
    send(&mut first, 1, 2, 2, Kind::Processed);
    send(&mut second, 1, 3, 3, Kind::Processed);
    drop(a);
    assert!(Frame::read(&mut first).is_err());
    send(&mut second, 1, 2, 2, Kind::Processed);
    send(&mut second, 1, 4, 4, Kind::Processed);
    let replacement = launch(dir, ["owner", "2", "12", "counter.db"]);
    send(&mut direct, 1, 5, 5, Kind::Stale);
    send(&mut second, 1, 5, 5, Kind::Stale);
    let mut next = connect(replacement.1);
    send(&mut next, 1, 5, 5, Kind::Stale);
    send(&mut next, 2, 5, 5, Kind::Processed);
    drop(replacement);
    let restarted = launch(dir, ["owner", "3", "13", "counter.db"]);
    send(&mut connect(restarted.1), 3, 5, 5, Kind::Processed);
    drop(restarted);
    let db = atto_streams::Log::activate(&dir.join("counter.db"), 4, 14).unwrap();
    assert_eq!(db.total().unwrap(), 15);
}

#[test]
fn pressure_and_release() {
    use std::sync::mpsc;
    use std::time::Duration;
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let (ca, s, sk, c, ck) = credentials();
    for (name, b) in [
        ("ca", &ca),
        ("server", &s),
        ("key", &sk),
        ("allowed", &c),
        ("client", &c),
        ("client-key", &ck),
    ] {
        fs::write(dir.join(format!("{name}.der")), b).unwrap();
    }
    let connect = |addr| {
        atto_transport::connect(addr, "localhost".into(), ca.clone(), c.clone(), ck.clone())
            .unwrap()
    };

    let owner = launch(dir, ["owner", "1", "11", "counter.db"]);
    let mut peers = (0..32).map(|_| connect(owner.1)).collect::<Vec<_>>();
    let lock = rusqlite::Connection::open(dir.join("counter.db")).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|scope| {
        for (i, p) in peers.iter_mut().enumerate() {
            let tx = tx.clone();
            scope.spawn(move || {
                let mut f = Frame {
                    kind: Kind::Send,
                    schema: 1,
                    sender: 2,
                    actor: 3,
                    correlation: 100 + i as u64,
                    incarnation: 11,
                    epoch: 1,
                    payload: 1u64.to_be_bytes().to_vec(),
                };
                f.write(&mut *p).unwrap();
                let reply = Frame::read(p).unwrap();
                f.payload.clear();
                f.kind = reply.kind;
                assert_eq!(reply, f);
                tx.send((i, reply.kind)).unwrap();
            });
        }
        drop(tx);
        let mut blocked = vec![];
        for _ in 0..16 {
            let (i, kind) = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(kind, Kind::Full);
            blocked.push(i);
        }
        lock.execute_batch("ROLLBACK").unwrap();
        let mut processed = 0;
        for (_, kind) in rx {
            assert_eq!(kind, Kind::Processed);
            processed += 1
        }
        assert_eq!(processed, 16);
        blocked
    })
    .into_iter()
    .for_each(|i| send(&mut peers[i], 1, 100 + i as u64, 1, Kind::Processed));
    drop(peers);
    drop(lock);
    drop(owner);
    let db = atto_streams::Log::activate(&dir.join("counter.db"), 2, 12).unwrap();
    assert_eq!(db.total().unwrap(), 32);
    println!("32 concurrent senders, 16 backpressured, 32 durable effects after retry");
}
