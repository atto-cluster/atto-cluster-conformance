//! Single local link for one fault-injection test. Both ends continue
//! authenticating one another. Only the encrypted return path can be cut.
use std::{
    io::{self,Read,Write},
    net::{SocketAddr,TcpListener,TcpStream},
    sync::{Arc,atomic::{AtomicBool,AtomicUsize,Ordering}},
    thread,
};

#[derive(Default)]
pub(super) struct ReplyPath {
    isolated:Arc<AtomicBool>,
    dropped:Arc<AtomicUsize>,
}

impl ReplyPath {
    pub fn attach(&self,destination:SocketAddr)->SocketAddr {
        assert!(destination.ip().is_loopback());
        let server=TcpListener::bind("127.0.0.1:0").unwrap();
        let addr=server.local_addr().unwrap();
        let (blocked,dropped)=(self.isolated.clone(),self.dropped.clone());
        thread::spawn(move || {
            let (mut app,_)=server.accept().unwrap();
            drop(server);
            let mut broker=TcpStream::connect(destination).unwrap();
            app.set_nodelay(true).unwrap();
            broker.set_nodelay(true).unwrap();
            let mut requests=app.try_clone().unwrap();
            let mut upstream=broker.try_clone().unwrap();
            let writer=thread::spawn(move || {
                let _=io::copy(&mut requests,&mut upstream);
            });
            let mut buf=[0;4096];
            while let Ok(n)=broker.read(&mut buf) {
                if n==0 {break;}
                if blocked.load(Ordering::Acquire) {
                    dropped.fetch_add(n,Ordering::Release);
                } else if app.write_all(&buf[..n]).is_err() {break;}
            }
            let _=app.shutdown(std::net::Shutdown::Both);
            let _=writer.join();
        });
        addr
    }
    pub fn isolate(&self) {self.isolated.store(true,Ordering::Release);}
    pub fn discarded(&self)->usize {self.dropped.load(Ordering::Acquire)}
}
