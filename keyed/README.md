# Static keyed topology

Check out the exact quorum and registry revisions in the keyed-groups
workflow beside this directory. Build atto-quorum in the quorum checkout,
set ATTO_QUORUM to the binary and run `cargo test --manifest-path keyed/Cargo.toml --test three_groups -- --nocapture`
from the conformance root.

The native test starts fifteen voter processes on one machine, with three
independent CAs, seven virtual shards and ten scoped platform identities.
Each actor executes the same Atto Fold guest. Distinct input bits make
misrouting observable in the per-group aggregate. All five voters in each
group must agree before the test advances. It stops a complete group,
requires the other two to commit and then restores the original databases
and exercises duplicate suppression with a newly constructed client.

The fixture trusts a single host-selected scope and a fixed external binding
of full canonical OAID bytes to unique numeric slots. Each group has a
separate authenticated client. The daemon still receives numeric Fold IDs.
There is no dynamic registration, server-side OAID admission, live remapping
between these three groups or multi-host qualification here. Do not change
the manifest behind a live store.
