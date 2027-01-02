//! Independent Atto applications, two broker processes and a real keyed
//! Raft guest. All transport and credential handling stays in the std host.
#[path="../../quorum/tests/support/keyed_lab.rs"]
mod lab;
use lab::{Lab,BUDGET,actor,wait};
use atto_broker::keyed::{self,Call,Reply,Op,Status,Pair};
use atto_consensus::oaid_client::{Cluster,Proxy,Route,Sessions,now};
use atto_transport::{Listener,connect};
use std::{
    env,fs,io::{self,BufRead,BufReader,Write},net::{TcpListener,TcpStream},
    path::Path,process::{Child,ChildStdout,Command,Stdio}
};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {let _=self.0.kill();let _=self.0.wait();}
}

struct Guest(Process,BufReader<ChildStdout>);
impl Guest {
    fn new(name:&str)->Self {
        let mut child=Command::new(env::var_os("ATTO_WORKER_BIN").unwrap())
            .arg(format!("{name}-worker")).current_dir(if name=="llvm-wasm" {"llvm"} else {name})
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out=BufReader::new(child.stdout.take().unwrap());
        let mut guest=Self(Process(child),out);
        assert_eq!(guest.read(),0);
        guest
    }
    fn read(&mut self)->u64 {
        let mut line=String::new();
        assert!(self.1.read_line(&mut line).unwrap()>0,"guest exited");
        line.trim().strip_prefix("COUNTER ").expect("guest protocol").parse().unwrap()
    }
    fn receive(&mut self,value:u64)->u64 {
        let input=self.0.0.stdin.as_mut().unwrap();
        writeln!(input,"{value}").unwrap();
        input.flush().unwrap();
        self.read()
    }
    fn finish(mut self) {
        drop(self.0.0.stdin.take());
        assert!(self.0.0.wait().unwrap().success());
    }
}

type Client=rustls::StreamOwned<rustls::ClientConnection,TcpStream>;

// Each front door has its own test trust root and pinned application.
// The upstream is the cluster's one logical application role. Brokers
// cannot submit administrative commands through this authenticated stream.
fn start_broker(root:&Path,name:&str)->(Process,Client) {
    use rcgen::*;
    let dir=root.join(name);
    fs::create_dir(&dir).unwrap();
    let mut p=CertificateParams::default();
    p.is_ca=IsCa::Ca(BasicConstraints::Unconstrained);
    let ca_key=KeyPair::generate().unwrap();
    let ca=p.self_signed(&ca_key).unwrap();
    let leaf=|name:&str|{
        let k=KeyPair::generate().unwrap();
        let cert=CertificateParams::new(vec![name.to_string()]).unwrap()
            .signed_by(&k,&ca,&ca_key).unwrap();
        (cert.der().to_vec(),k.serialize_der())
    };
    let (cert,key)=leaf("broker.test");
    let (app,app_key)=leaf("app.test");
    fs::write(dir.join("root"),ca.der()).unwrap();
    fs::write(dir.join("cert"),&cert).unwrap();
    fs::write(dir.join("key"),key).unwrap();
    fs::write(dir.join("app"),&app).unwrap();
    let mut process=Process(Command::new(env::current_exe().unwrap()).arg("broker").arg(name)
        .current_dir(root).stdout(Stdio::piped()).spawn().unwrap());
    let mut line=String::new();
    BufReader::new(process.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let addr=line.trim().parse().unwrap();
    let stream=connect(addr,"broker.test".into(),ca.der().to_vec(),app,app_key).unwrap();
    assert_eq!(stream.conn.peer_certificates().unwrap()[0].as_ref(),cert.as_slice());
    (process,stream)
}

fn broker(name:&str) {
    let dir=Path::new(name);
    let read=|file:&str|fs::read(dir.join(file)).unwrap();
    let tls=Listener::new(read("root"),read("cert"),read("key"),read("app")).unwrap();
    let cluster=Cluster::read("proxy".as_ref()).unwrap();
    let domain=cluster.domain.clone();
    let pin=cluster.client.clone();
    let mut upstream=Sessions::new(cluster,pin,fs::read("proxy/client.key.der").unwrap());
    let listener=TcpListener::bind("127.0.0.1:0").unwrap();
    println!("{}",listener.local_addr().unwrap());
    io::stdout().flush().unwrap();
    let mut down=tls.accept(listener.accept().unwrap().0).unwrap();
    loop {
        let result=keyed::relay(&mut down,domain.scope(),domain.groups,now,|request| {
            let response=upstream.call(request).map_err(|_|io::ErrorKind::ConnectionAborted)?;
            eprintln!("relay={name} sequence={} status={:?} state={}",
                request.sequence,response.status,response.state);
            if name=="a" && request.sequence==4 && response.status==Status::Processed {
                // Commit has happened. Lose the response on purpose.
                std::process::exit(42);
            }
            Ok(response)
        });
        if result.is_err() {break;}
    }
}

fn delivery(route:Route,key:&[u8],sequence:u64,value:u64)->Call {
    Call{op:Op::Deliver,group:route.group,other:route.group,term:route.term,
        generation:route.generation,sequence,value,state:0,deadline_ms:now()+6000,key:key.to_vec()}
}

fn main() {
    if env::args().nth(1).as_deref()==Some("broker") {
        return broker(&env::args().nth(2).unwrap());
    }
    let (left_name,right_name)=match env::var("ATTO_PAIR").as_deref() {
        Err(env::VarError::NotPresent)|Ok("jvm")=>("java","graal"),
        Ok("native")=>("llvm","forge"),
        Ok("managed")=>("cranelift","net"),
        Ok("web")=>("wasm","llvm-wasm"),
        _=>panic!("unknown guest pair"),
    };
    let mut sender=Guest::new(left_name);
    let mut responder=Guest::new(right_name);
    let root=tempfile::tempdir().unwrap();
    let mut lab=Lab::new(root.path());
    for g in 0..3 {lab.start(g);}
    let config=root.path().join("proxy");
    let domain=Cluster::read(&config).unwrap().domain;
    let mut app=Proxy::open(&config,false).unwrap();
    let mut admin=Proxy::open(&config,true).unwrap();
    let key=actor(21);
    let v1=sender.receive(11);
    assert_eq!(v1,11);
    let first=app.send(&key,1,v1,BUDGET).unwrap();
    assert_eq!(first.state,11);
    let route=admin.resolve(&key,now()+3000).unwrap();

    let (mut a,left)=start_broker(root.path(),"a");
    let (mut b,right)=start_broker(root.path(),"b");
    let mut pair=Pair::new(left,right);
    let send=|pair:&mut Pair<Client>,r:Route,seq,value|->Reply {
        pair.call(&delivery(r,&key,seq,value),domain.scope(),domain.groups,now).unwrap()
    };
    let v2=responder.receive(first.state);
    let second=send(&mut pair,route,2,v2);
    assert_eq!((v2,second.status,second.state),(11,Status::Processed,33));
    let v3=sender.receive(second.state);
    let third=send(&mut pair,route,3,v3);
    assert_eq!((v3,third.status,third.state),(44,Status::Processed,110));
    let v4=responder.receive(third.state);
    let fourth=send(&mut pair,route,4,v4);
    assert_eq!((v4,fourth.status,fourth.state),(121,Status::Processed,341));
    assert_eq!(a.0.wait().unwrap().code(),Some(42),"lost response path was not exercised");
    // The remaining broker is disconnected too. Reconnect with fresh
    // credentials and repeat the same identity after live migration.
    b.0.kill().unwrap();
    b.0.wait().unwrap();
    let attempt=delivery(route,&key,4,v4);
    assert_eq!(pair.call(&attempt,domain.scope(),domain.groups,now),Err(keyed::Failure::Uncertain));
    let target=(route.group+1)%3;
    let revoked=admin.freeze(route,&key,target,now()+4000).unwrap();
    assert_eq!(revoked.status,Status::Processed);
    let current=wait("destination install",||admin.resolve(&key,now()+2500)
        .filter(|r|r.group==target && r.generation==2));
    let (_a,new_a)=start_broker(root.path(),"a2");
    let (_b,new_b)=start_broker(root.path(),"b2");
    pair.install(0,new_a).unwrap();
    pair.install(1,new_b).unwrap();
    assert_eq!(send(&mut pair,route,5,1).status,Status::Stale);
    let replay=send(&mut pair,current,4,v4);
    assert_eq!((replay.status,replay.state),(Status::Processed,341));
    let v5=sender.receive(replay.state);
    let fifth=send(&mut pair,current,5,v5);
    assert_eq!((v5,fifth.status,fifth.state),(385,Status::Processed,1067));
    let v6=responder.receive(fifth.state);
    let last=app.send(&key,6,v6,BUDGET).unwrap();
    assert_eq!((v6,last.state,last.sequence,last.generation),(1188,3322,6,2));
    sender.finish();
    responder.finish();
    println!("canonical {left_name} and {right_name} guests, three Raft groups, two active brokers, lost receipt, cold reconnect and migrated generation=2 state=3322");
}
