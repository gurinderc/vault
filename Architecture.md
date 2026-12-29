# Vault
## Software Design Document (SDD)

**Version:** 1.0   
**Status:** Proposed — Architecture Baseline  
**Project:** Distributed Content-Addressable Storage and Versioning Platform

---

# 1. Executive Summary

Vault is a distributed content-addressable storage platform designed to store, version, verify and reconstruct files and structured data using immutable cryptographically identified objects.

The platform combines content-addressable storage, content-defined chunking, deduplication, Merkle trees, incremental snapshots, distributed replication and automated garbage collection.

Vault is designed as an independent storage platform rather than an application-specific backup utility.

Its primary engineering objective is to guarantee that committed snapshots remain recoverable and verifiable despite storage-node failures, interrupted operations and physical storage corruption.

## 1.1 Primary Objectives

- Store immutable objects identified by cryptographic hashes.
- Deduplicate identical content across files and snapshots.
- Support content-defined chunking and compression.
- Maintain three physical replicas across distinct storage nodes.
- Provide strongly consistent metadata operations.
- Support multiple physical storage backends.
- Create and reconstruct incremental snapshots.
- Detect corruption through cryptographic verification.
- Recover automatically from interrupted operations.
- Reclaim unused storage without deleting referenced data.
- Provide a complete management interface and gRPC API.

## 1.2 Non-Goals for v1

The following are explicitly outside the initial implementation scope:

- Cross-region replication.
- Erasure coding.
- Custom consensus algorithms.
- Public anonymous object access.
- Blockchain-based integrity verification.
- Multi-cloud storage federation.
- Client-side encrypted deduplication across independent tenants.
- Fully distributed metadata sharding.

These remain potential future extensions.

---

# 2. Architecture Decisions

The following decisions constitute the approved architectural baseline.

| Decision | Selection |
|---|---|
| Deployment | Distributed |
| Initial topology | Three combined nodes |
| Replication factor | Three |
| Write durability threshold | Two distinct durable replicas |
| Placement | Automatic, capacity-aware |
| Node architecture | Combined services |
| Communication | gRPC throughout |
| Core language | Rust |
| Metadata | PostgreSQL |
| Coordination | etcd |
| PostgreSQL HA | Patroni |
| Hashing | BLAKE3-256 |
| Chunking | FastCDC |
| Compression | Zstandard |
| Frontend | React + TypeScript |

## 2.1 Architectural Principles

1. Objects are immutable after publication.
2. Object identity is independent of physical storage location.
3. Metadata is authoritative for logical object and snapshot state.
4. Physical object data must be durable before metadata references become committed.
5. Every committed snapshot must have at least two durable replicas for every referenced object.
6. Operations must be idempotent and recoverable.
7. Destructive operations require authoritative metadata validation and fencing.
8. Storage backends must implement identical logical behaviour.
9. The system must expose sufficient operational information to diagnose failures.
10. Correctness takes priority over availability during conflicting distributed operations.

---

# 3. System Architecture

## 3.1 Logical Architecture

Vault consists of five logical layers.

### Presentation Layer
React and TypeScript management interface.

Responsibilities:
- Cluster overview.
- Storage utilisation.
- Snapshot management.
- Integrity monitoring.
- Replication visibility.
- Administrative operations.

### API Layer
gRPC services implemented using Rust, Tonic and Prost.

Responsibilities:
- Client communication.
- Authentication and authorisation.
- Streaming transfers.
- Request validation.
- Operation tracking.
- Structured error handling.

### Control Plane

Responsibilities:
- Metadata management.
- Cluster membership.
- Object placement.
- Snapshot publication.
- Replication coordination.
- Garbage-collection coordination.
- Recovery scheduling.

### Data Plane

Responsibilities:
- Object transfers.
- Replica creation.
- Object retrieval.
- Physical integrity verification.
- Storage repair.

### Storage Layer

Responsibilities:
- Content-addressable objects.
- Filesystem storage.
- Append-only storage.
- Compression.
- Physical indexing.
- Durable writes.

## 3.2 Node Architecture

Every Vault node runs the same application services.

Each node contains:

- Vault node process.
- gRPC server.
- Object repository.
- Replication worker.
- Placement worker.
- Snapshot worker.
- Integrity worker.
- Garbage-collection worker.
- Recovery worker.
- PostgreSQL HA participation.
- etcd membership.

Services may execute independently inside the node process or as internal worker tasks.

The architecture must permit future separation of control-plane and data-plane services without changing public APIs.

## 3.3 Initial Deployment Topology

Three nodes are deployed across independent physical failure domains where possible.

Each node has:

- CPU resources.
- Memory.
- Local storage.
- Network connectivity.
- Persistent node identity.
- Configured storage backend.

The initial topology tolerates one storage-node failure without losing committed data, assuming two other replicas remain independently durable.

---

# 4. Technology Stack

| Component | Technology |
|---|---|
| Programming language | Rust |
| Async runtime | Tokio |
| RPC framework | Tonic |
| Serialization | Protocol Buffers |
| Hashing | BLAKE3 |
| Content-defined chunking | FastCDC |
| Compression | Zstandard |
| Metadata database | PostgreSQL |
| Database HA | Patroni |
| Coordination | etcd |
| Frontend | React |
| Frontend language | TypeScript |
| UI styling | Tailwind CSS |
| Telemetry | OpenTelemetry |
| Metrics | Prometheus-compatible |
| Deployment | Docker Compose initially |
| Testing | Rust test framework and fault injection |

Dependencies must be pinned and managed through the Cargo workspace.

Storage format and network protocol compatibility must not depend on incidental library defaults.

---

# 5. Core Data Model

## 5.1 Object Identity

Each logical object is identified by a 256-bit BLAKE3 hash.

Object identity is calculated from the original, uncompressed content.

Conceptually:

    Object ID = BLAKE3(original_chunk_bytes)

Compression does not affect logical identity.

An object must have:

- Object ID.
- Original size.
- Stored size.
- Compression algorithm.
- Format version.
- Creation metadata.
- Integrity information.

Object identifiers must be exactly 32 bytes.

## 5.2 Object Representation

Logical object representation:

    Object {
        object_id
        original_size
        stored_size
        compression_type
        format_version
        checksum
        created_at
    }

Physical representations may differ between nodes without changing logical object identity.

## 5.3 Object Lifecycle

The logical lifecycle consists of:

    RECEIVING
        |
        v
    STAGED
        |
        v
    REPLICATING
        |
        v
    DURABLE
        |
        v
    REFERENCED

Deletion is a separate lifecycle.

Physical replica state is tracked independently from logical object state.

Replica states:

- PENDING
- RECEIVING
- STAGED
- DURABLE
- VERIFYING
- CORRUPT
- MISSING
- DELETING
- DELETED

A logical object may be durable with two replicas while its third replica is still being created.

---

# 6. Chunking and Compression

## 6.1 Chunking

FastCDC will be used for content-defined chunking.

Initial configuration:

| Parameter | Value |
|---|---:|
| Minimum chunk | 256 KB |
| Target chunk | 1 MB |
| Maximum chunk | 4 MB |

These values are initial benchmark parameters, not immutable protocol requirements.

The chunker must provide deterministic boundaries for identical input and configuration.

Chunking must operate as a streaming process to avoid loading entire files into memory.

## 6.2 Compression

Zstandard will be used for object compression.

Compression is performed after content identity has been calculated.

The stored object must preserve:

- Original content size.
- Compressed content size.
- Compression algorithm.
- Compression format version.

Decompression must be followed by content-hash verification.

The system must reject malformed compressed data and enforce configured decompression limits.

---

# 7. Merkle Tree and Integrity Model

## 7.1 Purpose

Merkle trees provide deterministic cryptographic verification of files, directories and complete snapshots.

The system must support:

- Whole-snapshot verification.
- File-level verification.
- Chunk-level verification.
- Inclusion proofs.
- Snapshot comparison.

## 7.2 Hash Construction

Use domain-separated hashing to prevent ambiguity between different object types.

Conceptual definitions:

    ChunkHash =
        BLAKE3("vault:chunk:v1" || chunk_bytes)

    FileHash =
        BLAKE3("vault:file:v1" || file_metadata || ordered_chunk_hashes)

    DirectoryHash =
        BLAKE3("vault:directory:v1" || sorted_child_entries)

    SnapshotRoot =
        BLAKE3("vault:snapshot:v1" || root_directory_hash)

The exact binary encoding must be specified in the protocol documentation.

All integer encodings, string encodings, length prefixes and optional fields must be canonical.

Directory entries must use deterministic sorting.

## 7.3 File Metadata

The snapshot representation must explicitly define treatment of:

- File names.
- Directory names.
- Permissions.
- Timestamps.
- Symlinks.
- Empty files.
- Empty directories.
- Hard links.
- Sparse files.

Cross-platform restoration rules must be documented.

## 7.4 Verification

Verification must calculate hashes from actual retrieved content.

Metadata-only verification is insufficient.

A verification failure must identify:

- Snapshot ID.
- Manifest ID.
- Object ID.
- Node ID.
- Expected hash.
- Actual hash.
- Verification timestamp.
- Recovery status.

---

# 8. Storage Engine

## 8.1 Storage Abstraction

Both physical storage backends must implement a common Rust interface.

Conceptual contract:

    ObjectRepository:
        put(object_id, data)
        get(object_id)
        contains(object_id)
        delete(object_id, fence)
        sync()
        inspect(object_id)

### Contract Requirements

A successful put operation guarantees:

1. Complete object data has been written.
2. Content hash has been verified.
3. Physical publication has completed.
4. Required storage synchronisation has completed.
5. The object can be retrieved after process restart.

The interface must not expose backend-specific implementation details to higher layers.

## 8.2 Filesystem Backend

Object layout:

    vault-data/
        objects/
            ab/
                ab123...
            cd/
                cd456...
        staging/
        quarantine/

Write sequence:

1. Create temporary object file.
2. Write compressed payload.
3. Verify logical content.
4. Synchronise the file.
5. Atomically publish the object.
6. Synchronise the containing directory.
7. Return durable acknowledgement.

The implementation must handle duplicate writes safely.

An existing object must be verified before being treated as successfully stored.

## 8.3 Append-Only Backend

Segment layout:

    vault-data/
        segments/
            segment-00001.dat
            segment-00002.dat
        indexes/
            segment-00001.idx
            segment-00002.idx

Each record contains:

- Magic number.
- Format version.
- Object hash.
- Original size.
- Stored size.
- Compression algorithm.
- Header checksum.
- Payload.
- Record checksum.

The index maps object IDs to segment offsets and lengths.

The segment is authoritative. The index must be reconstructable from valid records.

Compaction must:

1. Create a new segment generation.
2. Copy live objects.
3. Verify copied records.
4. Synchronise new segments.
5. Publish a new index generation atomically.
6. Retain the old generation until publication is confirmed.
7. Reclaim obsolete segments safely.

Interrupted compaction must leave at least one valid recoverable generation.

---

# 9. Distributed Placement

## 9.1 Placement Algorithm

Use capacity-aware rendezvous hashing.

Inputs:

- Object ID.
- Eligible nodes.
- Available capacity.
- Node health.
- Failure domain.
- Replication factor.
- Placement epoch.

The algorithm ranks eligible nodes and selects three distinct destinations.

Placement decisions must be persisted.

Changing cluster membership must not silently change existing object placement.

## 9.2 Placement Rules

- No two replicas on the same node.
- Exclude unhealthy nodes.
- Exclude nodes without sufficient capacity.
- Prefer independent physical failure domains.
- Never silently reduce replication requirements.
- Persist placement decisions before replication.
- Use monotonically increasing placement epochs.
- Reject stale placement operations.

## 9.3 Placement Result

    PlacementDecision {
        object_id
        target_nodes[]
        replication_factor
        placement_epoch
    }

The placement service must support rebalancing and node draining.

---

# 10. Replication Protocol

## 10.1 Replication Policy

Replication factor: 3.

Minimum durable acknowledgements: 2.

| Durable replicas | Snapshot publication |
|---|---|
| 3 | Allowed |
| 2 | Allowed |
| 1 | Rejected |
| 0 | Rejected |

All acknowledgements must originate from distinct storage nodes.

The third replica may be completed asynchronously after the object reaches the two-copy durability threshold.

## 10.2 Replication Workflow

1. Receive new object.
2. Calculate and validate object identity.
3. Select three storage nodes.
4. Transfer data to selected nodes.
5. Each node verifies content.
6. Each node persists data.
7. Each node synchronises storage.
8. Each node returns durable acknowledgement.
9. Coordinator records acknowledgements.
10. Object becomes eligible for snapshot publication.

## 10.3 Replication Guarantees

- Replication requests are idempotent.
- Duplicate transfers cannot create duplicate logical objects.
- A durable acknowledgement means physical persistence has completed.
- Replica state is persisted independently.
- Missing replicas are detected.
- Under-replicated objects are repaired automatically.
- Stale placement epochs cannot overwrite newer decisions.

The system must expose under-replication as an operational condition.

---

# 11. Metadata Architecture

PostgreSQL is the authoritative application metadata database.

Patroni manages primary election and failover.

etcd provides coordination and membership state.

PostgreSQL must operate with strict synchronous replication, requiring at least one synchronous standby for acknowledged commits.

A metadata transaction must never be acknowledged solely because the primary accepted a write into volatile memory.

## 11.1 Database Tables

### nodes

Stores:

- Node ID.
- Address.
- Status.
- Capacity.
- Available capacity.
- Failure domain.
- Last heartbeat.
- Membership epoch.

### storage_pools

Stores:

- Pool ID.
- Node ID.
- Backend type.
- Capacity.
- Utilisation.
- Health.
- Configuration.

### objects

Stores:

- Object ID.
- Original size.
- Creation timestamp.
- Lifecycle state.
- Format version.

### object_replicas

Stores:

- Object ID.
- Node ID.
- Storage pool ID.
- Replica state.
- Placement epoch.
- Verification timestamp.

### manifests

Stores:

- Manifest ID.
- File metadata.
- File hash.
- Creation timestamp.

### manifest_chunks

Stores:

- Manifest ID.
- Chunk index.
- Object ID.
- Logical offset.
- Original chunk size.

### snapshots

Stores:

- Snapshot ID.
- Parent snapshot ID.
- Root hash.
- Status.
- Creation timestamp.
- Commit timestamp.

### snapshot_entries

Stores:

- Snapshot ID.
- Logical path.
- Entry type.
- Manifest reference.
- Directory metadata.

### operations

Stores:

- Operation ID.
- Operation type.
- Current state.
- Progress.
- Creation timestamp.
- Last update.
- Error information.

### idempotency_keys

Stores:

- Client identity.
- Idempotency key.
- Operation ID.
- Result reference.
- Expiry.

### gc_epochs

Stores:

- GC epoch.
- Status.
- Metadata boundary.
- Start timestamp.
- Completion timestamp.

### gc_candidates

Stores:

- GC epoch.
- Object ID.
- Candidate state.
- Fencing token.
- Revalidation timestamp.

## 11.2 Database Constraints

Required constraints:

- Object IDs must be 32 bytes.
- Snapshot IDs must be unique.
- Replica identity must be unique per object and node.
- Manifest chunk ordering must be unique.
- Snapshot references must point to valid manifests.
- Committed snapshots cannot be modified.
- Object deletion must not bypass reference protection.
- Idempotency keys must be unique within their client scope.

## 11.3 Snapshot Publication Transaction

Object transfers must occur outside the database transaction.

Publication sequence:

    BEGIN

    Validate snapshot operation.
    Validate manifests.
    Validate all referenced objects.
    Confirm >= 2 durable distinct replicas per object.
    Validate Merkle root.
    Confirm no conflicting deletion.
    Mark snapshot COMMITTED.
    Record commit timestamp.

    COMMIT

If the transaction fails, the snapshot must not become visible as committed.

If the commit succeeds but the client loses the response, the operation ID must allow the client to recover the result.

---

# 12. Snapshot Management

## 12.1 Snapshot Characteristics

Snapshots are immutable logical representations of a directory or dataset.

Each snapshot contains:

- Snapshot ID.
- Parent snapshot ID.
- Creation timestamp.
- Root Merkle hash.
- File and directory manifests.
- Object references.
- Commit state.

Snapshots must support historical reconstruction.

## 12.2 Snapshot Creation

1. Scan source dataset.
2. Identify changed files.
3. Apply content-defined chunking.
4. Calculate chunk identities.
5. Reuse existing objects where possible.
6. Upload new objects.
7. Replicate new objects.
8. Construct file manifests.
9. Construct directory Merkle tree.
10. Validate referenced object durability.
11. Publish snapshot transactionally.

## 12.3 Snapshot Restoration

Restoration must:

- Read committed snapshot metadata.
- Retrieve required manifests.
- Retrieve object content.
- Verify every reconstructed chunk.
- Reconstruct files in correct order.
- Verify resulting file and snapshot hashes.
- Report failures without silently producing incomplete output.

The restore process must support cancellation and resumable progress.

## 12.4 Snapshot Deletion

Deletion removes logical references.

Physical object deletion is deferred to garbage collection.

Snapshot deletion must be transactionally coordinated with active restoration and other operations.

---

# 13. Garbage Collection

## 13.1 Strategy

Use mark-and-sweep collection with transactional reference protection.

## 13.2 Collection Workflow

1. Start GC epoch.
2. Establish authoritative metadata boundary.
3. Identify committed snapshot roots.
4. Mark referenced manifests and objects.
5. Protect active operations.
6. Identify unreferenced objects.
7. Move candidates into quarantine.
8. Revalidate references and fencing epochs.
9. Commit logical deletion.
10. Delete physical replicas.
11. Record completion.

## 13.3 Safety Requirements

- Never delete referenced objects.
- Never delete objects protected by active snapshot operations.
- Never rely on stale metadata.
- Never trust an expired lease without fencing validation.
- Never delete an object solely because one node reports it as unused.
- Interrupted GC must be restartable.
- Physical deletion must be idempotent.

Logical deletion and physical deletion must be separate operations.

---

# 14. Recovery Architecture

Recovery is responsible for reconciling interrupted operations with authoritative metadata.

## 14.1 Recovery Scenarios

| Scenario | Recovery action |
|---|---|
| Interrupted upload | Verify staged object and resume |
| Missing replica | Schedule replication repair |
| Corrupt replica | Quarantine and repair |
| Incomplete snapshot | Resume or abort unpublished operation |
| Metadata failover | Reconcile operation using idempotency ID |
| Interrupted GC | Resume persisted GC epoch |
| Interrupted compaction | Select valid index generation |
| Node restart | Reconcile local objects and replica metadata |

## 14.2 Recovery Rules

- Metadata is authoritative for committed logical state.
- Recovery must not invent committed snapshots.
- Physical objects without metadata references are not automatically committed.
- Committed objects must be protected from premature deletion.
- Recovery must be safe to execute repeatedly.
- Every recovery operation must be observable.

---

# 15. gRPC API

All client and internal service communication uses gRPC.

## 15.1 Services

### ObjectService

- PutObject.
- GetObject.
- InspectObject.

### ReplicationService

- ReplicateObject.
- VerifyReplica.
- RepairReplica.

### SnapshotService

- CreateSnapshot.
- GetSnapshot.
- ListSnapshots.
- RestoreSnapshot.
- DeleteSnapshot.

### IntegrityService

- VerifyObject.
- VerifySnapshot.
- GetVerificationReport.

### ClusterService

- JoinNode.
- LeaveNode.
- Heartbeat.
- GetClusterStatus.
- DrainNode.

### AdminService

- StartGarbageCollection.
- GetGarbageCollectionStatus.
- RebalanceCluster.
- GetStorageStatus.
- GetDiagnostics.

## 15.2 RPC Requirements

All mutating operations must support idempotency identifiers.

Streaming transfers must support:

- Chunked messages.
- Explicit offsets.
- Transfer checksums.
- Cancellation.
- Resumption.
- Bounded message sizes.
- Deadlines.

All internal RPC calls require authenticated node identities.

Errors must use structured gRPC status codes and machine-readable details.

---

# 16. Security

## 16.1 Node Authentication

Mutual TLS is mandatory for node-to-node communication.

Every node has an independently identifiable cryptographic identity.

## 16.2 Client Authentication

All client operations require authentication.

Authorisation must distinguish:

- Read access.
- Write access.
- Snapshot management.
- Restore permissions.
- Administrative permissions.
- Cluster management.

## 16.3 Storage Security

- Restrictive filesystem permissions.
- Secure configuration handling.
- No secrets committed to source control.
- Audit logging for destructive operations.
- Authenticated object access.
- Verification of retrieved content.

Encryption at rest is a supported future capability, with key management separated from object storage.

---

# 17. React Management Interface

The management interface consists of five main sections.

## 17.1 Overview

Displays:

- Cluster health.
- Total logical storage.
- Total physical storage.
- Deduplication ratio.
- Compression ratio.
- Replica health.
- Recent operations.

## 17.2 Storage

Displays:

- Object inventory.
- Chunk inventory.
- Backend distribution.
- Node capacity.
- Storage utilisation.
- Physical replica placement.

## 17.3 Snapshots

Displays:

- Snapshot history.
- Snapshot relationships.
- Creation progress.
- Restoration progress.
- Snapshot comparison.
- Logical storage changes.

## 17.4 Integrity

Displays:

- Verification results.
- Corrupt objects.
- Missing replicas.
- Merkle root mismatches.
- Recovery progress.
- Repair history.

## 17.5 Cluster

Displays:

- Node membership.
- Node availability.
- Storage backend.
- Capacity and health.
- Replication status.
- Rebalancing activity.

---

# 18. Observability

OpenTelemetry instrumentation must be integrated into all major services.

## 18.1 Metrics

### Storage
- Logical bytes.
- Physical bytes.
- Unique object count.
- Deduplication ratio.
- Compression ratio.
- Read throughput.
- Write throughput.

### Replication
- Replica count.
- Under-replicated object count.
- Replication latency.
- Repair backlog.
- Replication failures.

### Integrity
- Objects verified.
- Corrupt objects.
- Missing objects.
- Verification failures.
- Repair success rate.

### Cluster
- Node availability.
- Metadata commit latency.
- gRPC request latency.
- Disk utilisation.
- CPU and memory usage.

Every long-running operation must have a traceable operation ID.

---

# 19. Testing Strategy

Testing is a primary engineering activity, not a final validation phase.

## 19.1 Unit Tests

Cover:

- Hashing.
- Chunking.
- Compression.
- Merkle calculations.
- Object lifecycle transitions.
- Manifest encoding.
- Placement selection.
- State-machine validation.

## 19.2 Storage Backend Conformance

Both storage backends must pass the same tests.

Tests include:

- Object write and retrieval.
- Duplicate writes.
- Hash verification.
- Interrupted writes.
- Restart recovery.
- Missing objects.
- Corrupted objects.
- Deletion.
- Compaction recovery.

## 19.3 Integration Tests

Cover:

- Three-node cluster startup.
- Object replication.
- Snapshot publication.
- Snapshot restoration.
- Metadata failover.
- Node replacement.
- Replica repair.
- Garbage collection.

## 19.4 Chaos Tests

Introduce:

- Random node termination.
- Network partitions.
- Delayed RPC messages.
- Duplicate RPC requests.
- Reordered messages.
- Disk-full conditions.
- Process crashes.
- Corrupted physical objects.
- Simultaneous snapshot operations.
- Concurrent GC and snapshot creation.

## 19.5 Required Invariants

**Invariant 1 — Committed data**

No committed snapshot can reference an object that failed its required durability checks at publication.

**Invariant 2 — Replication**

Every object referenced by a newly committed snapshot has at least two distinct durable replicas at commit time.

**Invariant 3 — Integrity**

Retrieved objects must match their expected cryptographic identity.

**Invariant 4 — Snapshot immutability**

Committed snapshots cannot be modified.

**Invariant 5 — Garbage collection**

No object referenced by a committed snapshot or protected active operation may be physically deleted.

**Invariant 6 — Recovery**

Recovery must never turn an incomplete snapshot into a committed snapshot.

**Invariant 7 — Idempotency**

Repeated execution of the same operation must not create duplicate logical objects or inconsistent snapshot state.

**Invariant 8 — Backend equivalence**

The same logical operations must produce equivalent results on both storage backends.

---

# 20. Performance Demonstration

## 20.1 Primary Demonstration

Import a 10GB directory into a three-node Vault cluster.

Create the initial snapshot.

Modify approximately 2% of the dataset.

Create a second snapshot.

Demonstrate that unchanged content is reused and only genuinely new chunks are stored.

## 20.2 Measurements

- Initial import time.
- Second snapshot time.
- Logical dataset size.
- Physical storage consumption.
- Unique chunk count.
- Reused chunk count.
- Newly stored bytes.
- Replication throughput.
- Restore throughput.
- Verification throughput.
- Peak memory usage.
- CPU utilisation.

## 20.3 Reliability Demonstration

During the same experiment:

1. Interrupt a node during object replication.
2. Restart the node.
3. Verify automatic recovery.
4. Terminate a node during snapshot creation.
5. Confirm that no partial snapshot becomes committed.
6. Restore the previous committed snapshot.
7. Corrupt an object replica.
8. Verify corruption detection and repair.
9. Interrupt garbage collection.
10. Restart and verify that referenced objects remain intact.

---

# 21. Development Milestones

| Milestone | Scope | Deliverable |
|---|---|---|
| M1 | Core types and hashing | Object identity and contracts |
| M2 | Filesystem storage | Durable object repository |
| M3 | Append-only storage | Second backend and recovery |
| M4 | Chunking and Merkle | Deterministic manifests |
| M5 | PostgreSQL metadata | Transactional state management |
| M6 | Cluster and placement | Three-node membership |
| M7 | Replication and snapshots | Distributed snapshot publication |
| M8 | Recovery and GC | Safe lifecycle management |
| M9 | gRPC and CLI | Complete API operations |
| M10 | React and chaos testing | Operational platform |

Each milestone requires automated tests and documented acceptance evidence before the next milestone is considered complete.

---

# 22. Repository Structure

    vault/
    ├── Cargo.toml
    │
    ├── crates/
    │   ├── vault-core/
    │   ├── vault-hashing/
    │   ├── vault-chunking/
    │   ├── vault-compression/
    │   │
    │   ├── vault-storage/
    │   ├── vault-storage-fs/
    │   ├── vault-storage-append/
    │   │
    │   ├── vault-metadata/
    │   ├── vault-placement/
    │   ├── vault-replication/
    │   ├── vault-snapshot/
    │   ├── vault-merkle/
    │   ├── vault-integrity/
    │   ├── vault-gc/
    │   ├── vault-recovery/
    │   ├── vault-cluster/
    │   │
    │   ├── vault-api/
    │   ├── vault-node/
    │   └── vault-cli/
    │
    ├── proto/
    │   └── vault/v1/
    │
    ├── migrations/
    │
    ├── web/
    │
    ├── deployment/
    │   ├── docker/
    │   ├── postgres/
    │   └── configuration/
    │
    ├── tests/
    │   ├── unit/
    │   ├── integration/
    │   ├── conformance/
    │   ├── chaos/
    │   ├── recovery/
    │   └── benchmarks/
    │
    └── docs/
        ├── architecture.md
        ├── consistency.md
        ├── object-lifecycle.md
        ├── replication.md
        ├── recovery.md
        └── security.md

---

# 23. Definition of Done — Vault v1

Vault v1 is considered complete when:

1. A three-node cluster can start and maintain membership.
2. Objects can be stored using both physical storage backends.
3. Identical content is deduplicated.
4. Content-defined chunking supports incremental snapshots.
5. Objects are replicated across three nodes.
6. Two durable replicas are sufficient for snapshot publication.
7. Metadata commits satisfy the defined strong-consistency guarantees.
8. Historical snapshots can be reconstructed exactly.
9. Merkle verification detects corrupted content.
10. Missing replicas can be repaired.
11. Garbage collection cannot delete live objects.
12. Interrupted operations recover safely.
13. The platform exposes its main operations through gRPC.
14. The React interface provides meaningful operational visibility.
15. The chaos test suite demonstrates preservation of committed data within the declared failure tolerance.

# 24. Final Engineering Guarantee

The central guarantee of Vault is:

**A successfully committed snapshot must remain reconstructable and cryptographically verifiable despite a single storage-node failure and interruptions during normal storage, replication, compaction, recovery or garbage-collection operations.**

Vault prioritises correctness, data integrity and recoverability over accepting writes during unsafe distributed conditions.

This guarantee is the foundation against which all implementation decisions and tests must be evaluated.

---

**Document status:** Architecture baseline for Vault v1.

**Implementation rule:** Any change affecting object identity, snapshot publication, replica durability, metadata consistency or garbage-collection safety must be reflected in this document and accompanied by updated invariant tests.
