//! Static, trusted OAID-to-Fold adapter for the conformance topology.
//! Client and store bindings must remain identical across restarts.
//! Numeric slot IDs are assigned explicitly, never truncated from a digest.
use atto_consensus::client::ActorProxy;
use atto_registry::keyed::{ActorId, Placement, Scope, Table};
use atto_transport::proxy::Failure;
use std::{collections::{BTreeMap, BTreeSet}, time::Duration};

pub struct StaticProxy<'a> {
    scope: Scope<'a>,
    table: Table<'a>,
    slots: BTreeMap<ActorId<'a>, u64>,
    groups: Vec<ActorProxy>,
}

impl<'a> StaticProxy<'a> {
    pub fn new(
        scope: Scope<'a>,
        version: u64,
        placement: &'a [Placement],
        slots: &[(&'a [u8], u64)],
        groups: Vec<ActorProxy>,
    ) -> Option<Self> {
        if !(1..=256).contains(&slots.len()) { return None; }
        let table = Table::new(version, groups.len().try_into().ok()?, placement)?;
        let mut seen = BTreeSet::new();
        let mut ids = BTreeMap::new();
        for &(bytes,slot) in slots {
            let actor = ActorId::parse(bytes,scope)?;
            if !(8..=263).contains(&slot) || !seen.insert(slot) || ids.insert(actor,slot).is_some() {
                return None;
            }
        }
        Some(Self { scope,table,slots:ids,groups })
    }

    /// No failover to another shard on loss of quorum. A new client may
    /// reissue an uncertain request with the same binding, sequence and value.
    pub fn send(&mut self, bytes: &[u8], seq: u64, value: u64, budget: Duration)
        -> Result<Placement,Failure> {
        let id = ActorId::parse(bytes,self.scope).ok_or(Failure::Invalid)?;
        let slot = *self.slots.get(&id).ok_or(Failure::Invalid)?;
        let target = self.table.locate(id).placement;
        self.groups[target.group as usize].send(slot,seq,value,budget)?;
        Ok(target)
    }
}
