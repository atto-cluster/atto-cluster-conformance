# atto-cluster-conformance

> Interoperability tests for the Atto distributed computing platform.

**Status: proposed architecture and implementation roadmap.** Capabilities below are design targets, not claims of existing implementation or production qualification.

## Mission

Prove distributed semantics across supported backends. [Atto Cluster](https://github.com/atto-cluster/atto-cluster) extends [AttoLang](https://github.com/atto-lang) from local actors to multi-process, multi-machine and regional execution while preserving logical actor identities.

## Responsibilities

- Golden wire vectors
- real multi-process tests
- mixed-backend matrices
- failure cases
- evidence manifests

## Architecture

Track compiler/runtime revision, transport, topology, fixture identity and observed outcomes. Cover same-backend and mixed-backend pairs, real processes, schema mismatch, disconnect and restart. Publish unsupported cases without inflating pass rates.

The language and compiler repositories remain authoritative for guest-language semantics. Proxy actors provide location-transparent communication; Theatre and Stage govern execution and placement; Ensemble provides group membership and routing; Director provides supervision. Reuse those contracts rather than introducing competing actor systems. Cluster components communicate through versioned interfaces and explicit capabilities. Local fast paths must preserve observable remote-path semantics.

## Design constraints

- Skipped or unexecuted cases never count as passing.
- Authenticate peers and authorize operations independently of network reachability.
- Bound memory, queues, decoding and concurrent work; propagate backpressure explicitly.
- Preserve isolated actor memory independence, including immutable guest backing. Shared-memory optimizations require compatible explicitly shared domains.
- Treat timeouts and partitions as ambiguous outcomes; distinguish admission, delivery and processing acknowledgments.
- Keep Atto Mini free of mandatory cluster dependencies.
- Support bare metal and ordinary cloud networks without mandatory Kubernetes or external brokers.
- Maintain backend-neutral contracts and explicit capability reporting.

## Implementation roadmap

1. Inventory backend capabilities.
2. run two-process fixtures.
3. qualify three-node mixed-backend runs.

Subsequent milestones include integration with existing runtime components, mixed-backend execution, failure recovery and operational documentation. API names and packaging remain subject to design review.

## Verification and acceptance

Primary qualification areas: Exact revision provenance, negative cases and reproducible results.

- Add positive and negative tests for each normative behavior.
- Exercise actual independent processes and network connections where applicable, not only mocks.
- Record exact source revisions, backend versions, configuration, test commands and outcomes.
- Report skipped, unsupported and unexecuted cases separately from passing cases.
- Use deterministic simulation and formal models for relevant invariants, then connect counterexamples to executable regression tests.
- Measure latency distributions and resource usage before making performance claims.

## Getting started and contributing

This repository is being initialized. Build commands, installation instructions, supported platforms and executable examples will be documented when an implementation and verification workflow are available. Contributions should identify the contract being implemented, failure behavior, compatibility impact and reproducible acceptance tests. Open an issue for architectural changes that affect other components.

## Related repositories

- [atto-cluster](https://github.com/atto-cluster/atto-cluster)
- [atto-node](https://github.com/atto-cluster/atto-node)
- [atto-transport](https://github.com/atto-cluster/atto-transport)
- [atto-wire](https://github.com/atto-cluster/atto-wire)
- [atto-discovery](https://github.com/atto-cluster/atto-discovery)
- [atto-theatre](https://github.com/atto-cluster/atto-theatre)
- [atto-ensemble](https://github.com/atto-cluster/atto-ensemble)
- [atto-ingress](https://github.com/atto-cluster/atto-ingress)
- [atto-consensus](https://github.com/atto-cluster/atto-consensus)
- [atto-storage](https://github.com/atto-cluster/atto-storage)
- [atto-deploy](https://github.com/atto-cluster/atto-deploy)
- [atto-mesh](https://github.com/atto-cluster/atto-mesh)
- [atto-edge](https://github.com/atto-cluster/atto-edge)
- [atto-observability](https://github.com/atto-cluster/atto-observability)
- [atto-cluster-cli](https://github.com/atto-cluster/atto-cluster-cli)
- [atto-cluster-simulation](https://github.com/atto-cluster/atto-cluster-simulation)
- [atto-cluster-formal](https://github.com/atto-cluster/atto-cluster-formal)
- [atto-cluster-benchmarks](https://github.com/atto-cluster/atto-cluster-benchmarks)

## License

A license has not been selected in this README. Consult the repository's LICENSE file when one is published.

## Mandatory implementation and testing language policy

**Only Rust and Atto (AttoLang) are approved for implementation or testing.** This applies to production code, prototypes, executable fixtures, test harnesses, integration tests, fuzzers, simulations, benchmarks and executable verification tooling. No other programming language is approved for these purposes. Documentation, declarative configuration and non-executable data are not programming-language exceptions. External technology references do not authorize other implementation or testing languages.

## Messaging and discovery architecture

Support ZeroMQ-inspired brokerless direct messaging, optional active-active live and durable brokers, and hybrid routing through Proxy actors. Distinguish network, node, service, actor and capability discovery. Reuse Theatre and Ensemble for activation and routing. Multiple active brokers and shard leaders are supported; exclusive ownership requires fencing and one authoritative writer per shard. Multi-writer replication requires compatible data semantics. Delivery topology is independent of durability and acknowledgment guarantees. These are design targets.

## Mandatory deployment portability: OCI optional

Atto Cluster must operate both with and without OCI containers. Native host processes on bare metal or virtual machines are a first-class deployment mode; OCI images and container runtimes are optional packaging and isolation integrations, not prerequisites. Kubernetes, Docker and containerd must not be required for cluster formation, Proxy messaging, discovery, consensus, storage or supervision. Use the same versioned protocols and logical identities in native, containerized and mixed clusters. Advertised endpoints, credentials, persistent state and resource limits must be explicit rather than inferred from container metadata. Native deployments must provide equivalent required security controls or fail closed when unavailable; container isolation alone is not sufficient. Qualification must include native-only, OCI-only and mixed-mode multi-process deployments, restart/rejoin and persistent-state recovery. Implementation and executable tests must use only Rust or Atto. These are mandatory design and acceptance requirements, not claims of existing support.


## Guarded Counter on Java and Graal

The two compiler jobs use separate checkouts and JVMs. Both consume the
same Atto source as [the broker Counter fixture](https://github.com/atto-lang/atto-platform-conformance/blob/1df2595e6faa8fe56cbd796ba2d71ce9ac5c11b5/fixtures/actors/persistence/durable_counter_broker_v1.atto).
The [state access rule](https://github.com/atto-lang/atto-spec/blob/28ea837c6b80cdde6df53c04fb38f6b7d321eaf2/language/actor-execution-classes-v1.md)
requires guarded actor access. Each job checks a direct-state mutation is
rejected before running four updates, four reads and six invalid requests.

The Java job executes the emitted class under the interpreter with the
compiler absent from its classpath. The Graal job validates the concrete
Truffle root type before invoking its CallTarget with three boxed signed
64-bit operands. Its scalar refinement check remains separate. The Rust
host owns the copied scalar state and all process I/O. These restricted
guests receive no network, file or storage capabilities. Worker mode is
a std conformance adapter. No language keyword, core or alloc API changes.

## Live JVM exchange

The Live JVM and broker interop workflow builds two independent compilers
and starts two guest workers, 15 native voter processes and two mutually
authenticated broker processes on the runner. Java and Graal each retain a
separate Counter state. Each receives the result of a real replicated Fold
turn and sends its own result back as the next input. Rust owns the std
host adapter, channel, broker connections, delivery numbers and placement
operations. The guest programs use ordinary guarded receive methods.

| Sequence | Sender | Counter result | Committed Fold state |
| --- | --- | ---: | ---: |
| 1 | Java | 11 | 11 |
| 2 | Graal | 11 | 33 |
| 3 | Java | 44 | 110 |
| 4 | Graal | 121 | 341 |
| 5 | Java | 385 | 1,067 |
| 6 | Graal | 1,188 | 3,322 |

Sequence 4 forces broker A to exit after reading the upstream commit and
before writing its reply. The same request must recover on B. Both paths
are then unavailable. After a committed move, fresh broker connections
must reject the previous owner and replay 341 at the new one. For sequence 6 a loopback test link drops encrypted replies from B while
requests to it still arrive. A must observe that B received the committed
state before the retry, return the same result, and remain alive alongside B.
The controller checks that bytes were actually dropped. A final direct
retry checks that brokered and direct paths share the same state.
The run exercises real message exchange under process failure on one host.
Only the Raft guest is durably replicated. The two JVM workers keep local
state and the adapter does not implement general guest Proxy syntax.

### Additional compiler pairs

The side-check Rust host uses the same broker Counter fixture and the
same process controller. Each worker must reject an unguarded mutation
and return the expected value for 256 signed boundary combinations before
it joins the exchange. The native workers load only the pinned compilers'
generated transition artifacts. The WebAssembly workers use an empty
import set. Processes communicate only through the std host adapter.

| Lane | First worker | Second worker |
| --- | --- | --- |
| native | LLVM shared object | Forge shared object |
| managed | Cranelift object linked into a shared library | .NET generated class under CoreCLR 10 |
| web | atto-source.rs emitting WebAssembly | LLVM emitting WebAssembly through Clang |

The .NET compiler is published as NativeAOT. Its generated guest in this
test runs under CoreCLR. The WebAssembly lane identifies its two actual
frontends explicitly. Neither uses a separate atto-source.wasm checkout.
This is restricted actor profile evidence. The live test does not establish
general language parity, standalone distributed scheduling inside each
backend or durable storage in the guest process.
