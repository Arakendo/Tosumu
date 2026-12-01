# Dev Container Development Environment

| Field | Value |
| --- | --- |
| Status | Parked; notes retained, no implementation commitment |
| Opened | 2026-09-03 |
| Last updated | 2026-09-03 |
| Owner | Development and qualification infrastructure |
| Target | Optional Linux development profile |
| Related ADRs | ADR-0003 |
| Related reviews | AR-0007, AR-0010 |
| Related plans | Cluster fault tolerance and replication; high-assurance engineering and evidence export |
| Depends on | A concrete reproducibility or onboarding need and reviewed container build inputs |

## Status And Disposition

Tosumu has no dev-container configuration today. A small optional Linux
development profile could reduce workstation setup drift, but it would not
qualify native Windows, macOS, iOS, Android, filesystem, storage-provider, or
failure behavior. No current implementation gate requires it, so this plan is
parked until one of the reopening triggers below occurs.

This environment is distinct from the planned production OCI artifacts for
`tosumu-daemon` and `tosumu-server`. Development images contain compilers,
shells, debuggers, and documentation tools that must not enter production
runtime images.

## Candidate Purpose

Provide one reproducible, optional Linux environment for ordinary contributor
work and fast pre-qualification checks. It should make toolchain identity and
setup failures visible without becoming the only supported way to build
Tosumu.

## Candidate Scope

- `.devcontainer/devcontainer.json` plus a small reviewed Dockerfile;
- pinned base-image identity and recorded supported host architectures;
- Rust stable with `rustfmt` and Clippy;
- a C compiler/linker for the independent FFI harness;
- PowerShell for Tosumu-owned provenance scripts;
- Python 3.12 and the pinned documentation requirements;
- the pinned Go toolchain needed by the independent crypto oracle;
- commands for formatting, linting, fast library/integration tests,
  dependency-provenance checking, strict MkDocs, the Go oracle, and the C
  harness; and
- a reproducible build/smoke command usable without a particular editor.

Reusable Dev Container Features may be evaluated, but each feature, base
image, installer, and downloaded tool belongs to the build-time dependency
and provenance review. Prefer a small Tosumu-owned Dockerfile when that makes
inputs easier to pin and inspect.

## Explicit Non-Goals

- Replacing native Windows or macOS development and qualification.
- Providing Xcode, iOS simulator, or physical-device evidence.
- Treating a Linux container pass as filesystem, durability, or platform
  qualification.
- Building the production daemon/server runtime image from the development
  image.
- Running the expensive benchmark, fuzz, sustained fault, or complete
  qualification corpus on every container start.
- Supplying repository, signing, K3s, Proxmox, hypervisor, device, or
  production credentials.
- Mounting a host Docker/Podman socket by default. Such a mount crosses the
  host-control boundary and requires a separate explicit use case and review.

## Candidate Slice 0: Reproducibility Baseline

- [ ] Record setup time and missing-tool friction on a clean Linux worker.
- [ ] Inventory exact Rust, C, PowerShell, Python, Go, and documentation inputs.
- [ ] Decide whether both `linux/amd64` and `linux/arm64` must be runnable.
- [ ] Define cache ownership and cleanup without retaining secrets or mutable
      qualification state.
- [ ] Confirm that the ordinary fast command set succeeds both inside and
      outside the environment.

## Candidate Slice 1: Optional Developer Profile

- [ ] Add the smallest pinned dev-container definition.
- [ ] Run as a non-root user with no privileged devices or host-control socket.
- [ ] Keep source and Cargo caches writable without broad host mounts.
- [ ] Add a documented, editor-independent construction and smoke-test command.
- [ ] Verify formatting, strict Clippy, fast tests, dependency provenance,
      documentation, oracle, and C-harness paths.
- [ ] Record every skipped native or long-running evidence lane explicitly.

## Acceptance Boundary

A successful dev-container run establishes only that the named source revision
can be developed and exercised through the named commands in the recorded
Linux container profile. It does not establish release reproducibility,
production-image suitability, supported-platform behavior, durability,
mobile compatibility, or K3s readiness.

## Risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Environment becomes the unofficial sole build path | Native drift goes unnoticed | Keep native hosted/LAN qualification lanes and document the container as optional |
| Floating images or Features change silently | Reproducibility and provenance claims become false | Pin identities and review build-time downloads under AR-0010 |
| Development and production images converge accidentally | Tooling and credentials enlarge the production trust surface | Maintain separate Dockerfiles, purposes, tests, and artifact identities |
| Host container socket is mounted for convenience | Container gains effective host control | Exclude it by default and require separate threat review |
| Heavy checks run on every environment creation | Onboarding becomes slow and developers bypass the profile | Keep startup light; expose expensive evidence as explicit commands |

## Parking And Reopening Criteria

Keep this plan parked until at least one of these occurs:

- implementation of `tosumu-service`, `tosumu-daemon`, or `tosumu-server`
  creates repeated Linux environment setup pressure;
- the Proxmox CI laboratory needs a reproducible interactive debugging profile;
- a second independent contributor or consumer needs a documented development
  environment;
- a clean-host exercise demonstrates material toolchain drift; or
- production OCI work identifies a small shared version manifest that can be
  reused without coupling development and runtime images.

Reopening authorizes a baseline and dependency review, not automatic adoption
as a required development environment.

## Compatibility And Security

This parked plan changes no public API, on-disk format, WAL, recovery,
protector, or deployment guarantee. Any later implementation adds a
build-environment trust surface and must update dependency provenance and the
CI/CD laboratory threat model before receiving credentials or host access.

## Progress Log

### 2026-09-03

- Recorded the possible reproducibility and onboarding benefit.
- Separated the optional Linux development profile from production daemon and
  server OCI artifacts.
- Parked implementation because current work does not yet demonstrate enough
  setup friction to justify maintaining another build surface.

## References

- `docs-site/Specifications/Tosumu Software Design Document.md` §22
- `docs-git/Plans/cluster-fault-tolerance-and-replication.md`
- `docs-git/Plans/high-assurance-engineering-and-evidence-export.md`
- `docs-git/CI-CD Requirements/shared-security-and-evidence-requirements.md`
