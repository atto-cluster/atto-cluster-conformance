use atto_consensus::client::ActorProxy;
use atto_keyed_conformance::StaticProxy;
use atto_registry::keyed::{Placement,Scope};
use atto_transport::{connect, proxy::{Failure,Identity}};
use rcgen::{BasicConstraints,CertificateParams,IsCa,KeyPair};
use std::{fs,io::Read,net::{SocketAddr,TcpListener},path::Path,
    process::{Child,Command},thread,time::{Duration,Instant}};

const SCOPE: Scope = Scope { tenant:"tenant-a",namespace:"commerce",actor_type:"shopping_cart" };
const EXPECTED: [usize;10] = [1,0,1,0,0,1,0,2,2,2];
const BUDGET: Duration = Duration::from_secs(20);
struct Voter(Child);
impl Drop for Voter {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Group {
    root: tempfile::TempDir,
    peers: [SocketAddr;5],
    ca: Vec<u8>,
    roles: Vec<(Vec<u8>,Vec<u8>)>,
    children: Vec<Voter>,
}

impl Group {
    fn new(held: &mut Vec<TcpListener>) -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let key = KeyPair::generate().unwrap();
        let ca = params.self_signed(&key).unwrap();
        let roles: Vec<_> = (1..=7).map(|id| {
            let k = KeyPair::generate().unwrap();
            let p = CertificateParams::new(vec![format!("voter-{id}.test")]).unwrap();
            (p.signed_by(&k,&ca,&key).unwrap().der().to_vec(),k.serialize_der())
        }).collect();
        let peers: [SocketAddr;5] = std::array::from_fn(|_| {
            let s = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = s.local_addr().unwrap();
            held.push(s);
            addr
        });
        let endpoints = peers.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        for i in 0..5 {
            let dir = root.path().join(i.to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("ca.der"),ca.der()).unwrap();
            fs::write(dir.join("peers"),&endpoints).unwrap();
            fs::write(dir.join("key.der"),&roles[i].1).unwrap();
            for (j,(leaf,_)) in roles.iter().enumerate() {
                fs::write(dir.join(format!("{}.der",j+1)),leaf).unwrap();
            }
        }
        Self { root,peers,ca:ca.der().to_vec(),roles,children:vec![] }
    }

    fn start(&mut self, path: &Path) {
        assert!(self.children.is_empty());
        for i in 0..5 {
            let child = Command::new(path).current_dir(self.root.path().join(i.to_string()))
                .arg((i+1).to_string()).spawn().unwrap();
            self.children.push(Voter(child));
        }
    }

    fn identity(&self, role: usize) -> Identity {
        Identity { ca:self.ca.clone(),leaf:self.roles[role-1].0.clone(),key:self.roles[role-1].1.clone() }
    }

    fn proxy(&self) -> ActorProxy {
        ActorProxy::new(self.peers,self.identity(6),self.identity(7))
    }

    fn view(&self, i: usize) -> Option<(u64,u64)> {
        let m = self.identity(6);
        let mut stream = connect(self.peers[i],format!("voter-{}.test",i+1),m.ca,m.leaf,m.key).ok()?;
        let mut bytes = [0u8;80];
        stream.read_exact(&mut bytes).ok()?;
        Some((u64::from_be_bytes(bytes[64..72].try_into().ok()?),
              u64::from_be_bytes(bytes[72..80].try_into().ok()?)))
    }

    fn agree(&self, expected: (u64,u64)) {
        let start = Instant::now();
        while !(0..5).all(|i| self.view(i) == Some(expected)) {
            assert!(start.elapsed() < BUDGET,"no convergence on {expected:?}");
            thread::sleep(Duration::from_millis(75));
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) { self.children.clear(); }
}

fn inputs() -> Vec<Vec<u8>> {
    let corpus: serde_json::Value = serde_json::from_str(include_str!("../../registry/tests/oaid-v1.json")).unwrap();
    corpus["vectors"].as_array().unwrap().iter().map(|v| {
        let hex = v["canonical_hex"].as_str().unwrap();
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i+2],16).unwrap()).collect()
    }).collect()
}

#[test]
fn keyed_groups_survive_loss_and_cold_recovery() {
    let path = std::env::var_os("ATTO_QUORUM").unwrap();
    let daemon = Path::new(&path).canonicalize().unwrap();
    let mut held = Vec::new();
    let mut groups: [Group;3] = std::array::from_fn(|_| Group::new(&mut held));
    drop(held);
    for g in &mut groups { g.start(&daemon); }
    let rows = [0,2,1,1,2,2,0].map(|group| Placement { group,epoch:1 });
    let keys = inputs();
    assert_eq!(keys.len(),EXPECTED.len());
    let slots: Vec<_> = keys.iter().enumerate().map(|(i,k)| (k.as_slice(),8+i as u64)).collect();
    let clients = |groups: &[Group;3]| groups.iter().map(Group::proxy).collect::<Vec<_>>();
    assert!(StaticProxy::new(SCOPE,1,&rows,&[slots[0],slots[0]],clients(&groups)).is_none());
    assert!(StaticProxy::new(SCOPE,1,&rows,&[slots[0],(slots[1].0,8)],clients(&groups)).is_none());
    let mut proxy = StaticProxy::new(SCOPE,1,&rows,&slots,clients(&groups)).unwrap();
    let mut cross = keys[0].clone();
    cross[7] = b'x';
    assert_eq!(proxy.send(&cross,1,2,BUDGET),Err(Failure::Invalid));
    let mut unregistered = keys[0].clone();
    *unregistered.last_mut().unwrap() = b'3';
    assert_eq!(proxy.send(&unregistered,1,2,BUDGET),Err(Failure::Invalid));
    let mut expected = [(0u64,0u64);3];
    for (i,key) in keys.iter().enumerate() {
        let value = 1u64 << i;
        let target = proxy.send(key,1,value,BUDGET).unwrap();
        assert_eq!(target.group as usize,EXPECTED[i]);
        expected[EXPECTED[i]].0 += 1;
        expected[EXPECTED[i]].1 += value;
    }
    for i in 0..3 { groups[i].agree(expected[i]); }
    println!("keyed groups: 15 voters, 10 typed actors, 7 virtual shards, totals {expected:?}");
    groups[1].children.clear();
    assert!(matches!(proxy.send(&keys[0],2,7,Duration::from_secs(1)),
        Err(Failure::Unavailable | Failure::Uncertain)));
    for i in [1,7] {
        proxy.send(&keys[i],2,5,BUDGET).unwrap();
        let group = EXPECTED[i];
        expected[group].1 += (1 << i) + 5;
        groups[group].agree(expected[group]);
    }
    drop(proxy);
    groups[1].start(&daemon);
    let mut reversed = slots.clone();
    reversed.reverse();
    let mut fresh = StaticProxy::new(SCOPE,1,&rows,&reversed,clients(&groups)).unwrap();
    for i in [0,2,5] { fresh.send(&keys[i],1,1 << i,BUDGET).unwrap(); }
    groups[1].agree(expected[1]);
    fresh.send(&keys[0],2,7,BUDGET).unwrap();
    expected[1].1 += 8;
    for i in 0..3 { groups[i].agree(expected[i]); }
    println!("keyed groups: unaffected groups committed, cold group replayed, totals {expected:?}");
}
