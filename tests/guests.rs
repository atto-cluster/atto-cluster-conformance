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

use atto_transport::{
    proxy::{Identity, Proxy},
    Listener,
};
use atto_wire::{Frame, Kind};
use std::{net::TcpListener, process::Command};
#[test]
fn aot_to_cranelift() {
    let d = tempfile::tempdir().unwrap();
    let elf = d.path().join("producer");
    assert!(Command::new("rust/target/debug/attoc-rust")
        .args(["compile", "guests/producer.atto", "-o"])
        .arg(&elf)
        .status()
        .unwrap()
        .success());
    let out = Command::new(&elf).output().unwrap();
    assert!(out.status.success());
    let value = i64::from_le_bytes(out.stdout.try_into().unwrap());
    assert_eq!(value, 14);
    let (ca, s, sk, c, ck) = credentials();
    let tls = Listener::new(ca.clone(), s, sk, c.clone()).unwrap();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = socket.local_addr().unwrap();
    let receiver = std::thread::spawn(move || {
        let mut session = tls.accept(socket.accept().unwrap().0).unwrap();
        let mut frame = Frame::read(&mut session).unwrap();
        assert_eq!(
            (
                frame.kind,
                frame.actor,
                frame.schema,
                frame.epoch,
                frame.incarnation,
                frame.sender,
                frame.correlation
            ),
            (Kind::Send, 3, 1, 1, 1, 2, 1)
        );
        assert_eq!(frame.payload, [0, 0, 0, 0, 0, 0, 0, 14]);
        let input = i64::from_be_bytes(frame.payload.as_slice().try_into().unwrap());
        let output = Command::new("cranelift/target/debug/attoc-cranelift")
            .args(["run", "guests/consumer.atto", &input.to_string()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result = String::from_utf8(output.stdout)
            .unwrap()
            .trim()
            .parse::<i64>()
            .unwrap();
        assert_eq!(result, 42);
        frame.kind = Kind::Processed;
        frame.payload.clear();
        frame.write(&mut session).unwrap();
        println!("Atto native ELF -> mTLS i64 {input} -> Cranelift {result}");
    });
    let mut proxy = Proxy::new(
        3,
        2,
        Identity {
            ca,
            leaf: c,
            key: ck,
        },
    );
    assert!(proxy.install(1, 1, vec![(addr, "localhost".into())]));
    assert_eq!(
        proxy.send(1, 1, value.to_be_bytes().to_vec()),
        Ok(Kind::Processed)
    );
    receiver.join().unwrap();
}
