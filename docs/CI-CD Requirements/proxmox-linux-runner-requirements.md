# Proxmox Linux Runner Requirements

## Intended Lanes

The Proxmox cluster initially supplies disposable x86-64 Linux build workers.
Later pools may host K3s recovery, storage, network, and replication fault
experiments. A cluster of machines is not automatically a set of independent
failure domains; shared power, switching, storage, quorum, and administration
must be recorded.

## Cluster Inventory

- [ ] Record each NUC alias, CPU/RAM/local storage, Proxmox and kernel versions,
      management address zone, and physical power/network dependencies.
- [ ] Record whether VM disks use node-local storage, shared storage, or a
      replicated provider, including controller and filesystem details.
- [ ] Identify correlated failures: one UPS, switch, router, storage enclosure,
      room, administrator, or Proxmox quorum.
- [ ] Reserve a dedicated Tosumu resource pool, VM-ID range, bridge/VLAN, and
      storage allocation with quotas.
- [ ] Keep the Proxmox management plane unreachable from ordinary test guests.

## Disposable Worker Template

- [ ] Build a versioned Linux cloud-image template from an identified source.
- [ ] Apply updates, CA roots, time sync, runner prerequisites, compiler tools,
      PowerShell, and the admitted Rust toolchain before sealing the template.
- [ ] Remove machine IDs, SSH host keys, cloud-init instance state, logs,
      package caches that are not intentionally retained, and all credentials.
- [ ] Configure a non-root runner account, read-only base intent where
      practical, bounded scratch disk, and no passwordless general-purpose
      privilege escalation.
- [ ] Generate unique machine identity and host keys on first boot.
- [ ] Prove clone, boot, one-job registration, evidence upload, shutdown, and
      destruction after success, failure, cancellation, and controller crash.

## Proxmox Controller

- [ ] Use a dedicated API identity limited to the Tosumu pool, VM-ID range,
      selected templates, network, and storage; prohibit host-shell and global
      administration.
- [ ] Keep the API credential on a small controller boundary, not inside the
      worker VM and not in arbitrary repository steps.
- [ ] Validate requested template, node, bridge, storage, CPU/RAM/disk bounds,
      and VM-ID before mutation.
- [ ] Tag every VM with commit/job/expiry identity and run a bounded orphan
      reaper that reports before deletion.
- [ ] Prevent concurrent jobs from reusing the same VM, disk, K3s namespace,
      port range, or fault-control identity.
- [ ] Expose only versioned allowlisted operations with typed bounded
      parameters; reject arbitrary command, API-path, target, and script
      passthrough from repository jobs.
- [ ] Resolve and audit exact VM, node, network, and storage targets before
      mutation, then bind them to an expiring operation identity.
- [ ] Prove that a controller restart, lost caller, expired lease, rejected
      request, and partial action either restore the bounded fault or disable
      further mutation for operator review.

## First Linux Admission Probe

- [ ] Manually dispatch a reviewed commit to a fresh clone.
- [ ] Record template hash/version, Proxmox node alias, VM boot ID, OS/kernel,
      CPU flags, memory, filesystem/mount options, clock source, Rust/Cargo, and
      native compiler/linker identities.
- [ ] Run format, strict Clippy, tests, docs, dependency-provenance check, C ABI
      harness, and a clean rebuild with bounded time/output.
- [ ] Hash retained artifacts and upload through a write-only or narrowly
      scoped evidence identity.
- [ ] Destroy the VM and prove that its registration is offline and disk is no
      longer attached.
- [ ] Confirm untrusted pull requests cannot allocate a worker or call the
      Proxmox controller.

## K3s And Fault-Laboratory Gate

Do not install K3s into the ordinary build template. Create a separate,
versioned topology whose requirements include:

- a named OCI registry and retention policy for images already exercised by
  standalone Docker/Podman fixtures;
- immutable image-digest selection rather than mutable deployment tags;
- exact K3s/container-runtime/CNI/CSI versions and manifests;
- one database authority per exclusive writable volume;
- explicit node, storage, control-plane, network, clock, and power fault
  controls;
- a control path outside the failure being injected;
- bounded recovery/RPO/RTO observations and independent state verification;
- cleanup/reseed semantics after every partition or node-loss experiment; and
- no claim that Proxmox node separation proves independent production failure
  domains.

### Candidate Laboratory Roles

The first topology should assign roles explicitly rather than grow as a set of
mutable multipurpose VMs. This is a candidate shape, not a claim that these
VMs or the underlying NUCs are independent production failure domains:

```text
Proxmox cluster
├── k3s-control-1
├── k3s-worker-1
├── k3s-worker-2
├── linux-ci
└── fault-controller / independent verifier

Mac mini M4
└── native macOS ARM64 and Apple-tooling lane
```

The fault controller and independent verifier must retain a control path that
is outside the guest, node, network segment, storage attachment, or K3s
component being disrupted. Build workers must not inherit fault-controller or
Proxmox authority.

### Staged Fault Corpus

Admit fault classes incrementally and preserve the cluster plan's claim
ladder. Early campaigns may include:

1. process termination during commit, checkpoint, backup, and restore;
2. graceful container termination, forced container kill, and pod replacement;
3. VM pause, reset, shutdown, and reboot;
4. K3s worker removal and control-plane unavailability;
5. bounded disk exhaustion, unavailable storage, interrupted backup
   publication, and deliberate stale-volume restoration;
6. asymmetric latency, packet loss, and network partitions between named
   nodes; and
7. only after replication and fencing admission, delayed replicas, isolated
   old authorities, promotion, rejoin, and failback schedules.

Each campaign must say whether it exercises process recovery, pod replacement,
node recovery, storage recovery, freshness detection, replication, promotion,
or failover. Success at one level must not be reported as evidence for a
stronger level.

### Evidence For Each Fault Run

In addition to the shared LAN-job record, retain:

- topology manifest and immutable Tosumu/OCI build identities;
- Proxmox node and VM aliases, guest boot IDs, K3s node identities, and the
  relevant container-runtime, CNI, CSI, filesystem, and storage-provider
  versions;
- scenario identifier, randomized seed when applicable, injected target,
  injection/recovery timestamps, and the exact fault-controller action;
- database identity and committed generation before injection;
- expected safe outcome, observed outcome, structured Tosumu diagnostics, and
  independent post-recovery verification;
- measured recovery time and any observed data-loss window; and
- cleanup, reseed, detached-volume, and residual-resource results.

“Works in the lab” is not a retained result unless the named subject, scenario,
failure boundary, and independent observation can be reconstructed.

## Deferred Until Separately Admitted

- privileged or host-networked repository workloads;
- direct guest access to Proxmox, router, switch, NAS, UPS, or Ceph credentials;
- release signing or production secrets;
- long-lived mutable K3s clusters used as qualification evidence;
- automatic destructive fault injection without exact target validation and a
  recovery controller.
