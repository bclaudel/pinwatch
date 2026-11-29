# Pinwatch

Linux monitoring and optional current-triggered protection for the supported ASUS
RTX 5090 connector sensors. A shared Rust library powers `pinwatch` (CLI and
unprivileged desktop companion) and `pinwatchd` (polling and optional controls).
Default operation is **monitor-only**. No installation, service activation, GPU
stress test, or real power/clock change is performed by building or testing.

## Supported hardware

Support follows the inspected `sus` implementation, including its locally added
current display. **Not every RTX 5090 has these sensors.** Both PCI IDs must match:

| NVIDIA device/vendor | ASUS subsystem/vendor | Reference model label |
|---|---|---|
| `0x2b8510de` | `0x89e31043` | ROG-ASTRAL-RTX5090-O32G |
| `0x2b8510de` | `0x8a2e1043` | ROG-ASTRAL-RTX5090-O32G-WHITE |
| `0x2b8510de` | `0x8a5a1043` | ROG- STRIX-RTX5090-032G-BTF |

The last label preserves the reference's spelling. No additional vendor backend
or guessed model support is implemented. Device UUID is the stable identity;
indices are convenience selectors only. PCI function is preserved from NVML.

The sensor is address `0x2b`, register `0x80`, fixed 24-byte SMBus **I²C block read**.
Six four-byte big-endian voltage/current records represent **six supply channels**.
These are not twelve independent contact measurements and no physical pin mapping
is verified. Pinwatch does not measure ground contacts or connector temperature.

## Install on Arch Linux

Build a local package as your normal user, then install the archive printed by the
helper:

```sh
sudo pacman -S --needed base-devel rust python
./scripts/package-arch.py
paru -U ./target/arch/pinwatch-VERSION-.../pinwatch-VERSION-1-x86_64.pkg.tar.zst
# Alternatively: sudo pacman -U <package-file>
```

The helper snapshots your checkout, including local edits, generates a checksummed
PKGBUILD, and runs `makepkg --check`. It uses Arch's native toolchain and enforces
Cargo.lock, including when launched from Nix/direnv; installed binaries have no Nix
store dependency. `--prepare-only` skips the build. Output stays in `target/arch/`.
Nothing is published to the AUR.

The package installs the binaries in `/usr/bin`, system/user units in
`/usr/lib/systemd`, the configuration in `/etc/pinwatch/pinwatch.toml`, and docs
in `/usr/share/doc/pinwatch`. Arch's systemd hooks create the `pinwatch` IPC group.
Installation does not start services, add users to groups, or change GPU settings.

### Configure and start

```sh
pinwatch devices
sudoedit /etc/pinwatch/pinwatch.toml
```

Keep `mode = "monitor"` initially. Set `gpu_uuid` to select one GPU. When the GPU
has several I²C adapters (NVIDIA cards have seven), map its UUID in `[adapters]` to
the sensor adapter's exact name as `pinwatch devices` prints it, for example
`"GPU-your-uuid" = "NVIDIA i2c adapter 1 at 1:00.0"`.
See the [example configuration](examples/pinwatch.toml). The file is readable by
all users and writable only by root.

```sh
sudo usermod -aG pinwatch YOUR_DESKTOP_USER
sudo modprobe i2c-dev
sudo systemctl enable --now pinwatchd.service
```

Log out and back in after changing groups. For module loading at boot, create
`/etc/modules-load.d/pinwatch.conf` containing `i2c-dev`. Check readings with
`pinwatch status` or `pinwatch watch`, and logs with `journalctl -u pinwatchd -f`.

For optional desktop notifications, run as your desktop user:

```sh
systemctl --user enable --now pinwatch-notify.service
```

See [desktop notifications](docs/notifications.md) for graphical-session
requirements. For active protection, review the [policy](docs/protection.md),
set `mode = "active"`, and restart the daemon. `mode = "dry_run"` reports proposals
without hardware changes.

### Upgrade or change configuration

Rebuild and install the new archive with `-U`; repeated development builds can
have the same version and will be reinstalled. Your modified configuration is
preserved. If packaged defaults also change, review `pinwatch.toml.pacnew`.
Restart to load the new configuration/binary:

```sh
sudo systemctl restart pinwatchd.service
systemctl --user restart pinwatch-notify.service  # if enabled; after an upgrade
```

#### Migrating `[adapters]` from bus numbers to names

Earlier versions mapped each GPU UUID to a global bus number (`= 1`). Bus numbers
depend on driver load order and change between boots; a stale number can point at
another GPU adapter or at a motherboard bus. Integer entries are now rejected
("invalid type: integer, expected a string") and the daemon will not start with
one. After installing the new package and **before** restarting the daemon (the
running daemon keeps its loaded configuration):

```sh
pinwatch --config /dev/null devices   # ignore the old file; lists adapter names
sudoedit /etc/pinwatch/pinwatch.toml  # "GPU-your-uuid" = "NVIDIA i2c adapter 1 at 1:00.0"
sudo systemctl restart pinwatchd.service
pinwatch devices                      # "*" marks the selected adapter
```

Use the name of the adapter your old number referred to **when it last worked**,
not the adapter that number has now. If unsure, verify with the daemon stopped,
reading exactly one candidate (do not sweep adapters):
`sudo pinwatch --uuid GPU-your-uuid --adapter "NVIDIA i2c adapter 1 at 1:00.0" status`.
Six channels near 12 V confirm the sensor; a wrong adapter typically fails with
`EIO`. The name includes the GPU's PCI location: after moving the card to another
slot, Pinwatch reports that no adapter has that name, and the entry must be updated.

### Uninstall

```sh
systemctl --user disable --now pinwatch-notify.service  # if enabled
sudo systemctl disable --now pinwatchd.service
sudo pacman -R pinwatch
# Alternatively: paru -R pinwatch
```

A modified configuration is retained as `.pacsave`; `--nosave` (`-n`, including
`-Rns`) discards that backup. Runtime/state data, restriction history and group
membership remain. Review enabled companion units in other user sessions too.
Stopping, restarting, or uninstalling never raises GPU caps or unlocks clocks.

### Service permissions

Systemd creates `/run/pinwatch` (`root:pinwatch`, 0750) and `/var/lib/pinwatch`
(0700). The socket is 0660, ownership locks 0644, and history 0600. Runtime locks
persist across service stops; never delete them while a Pinwatch poller is running.

The daemon runs as root with a `CAP_SYS_ADMIN` bounding set for NVIDIA controls,
restricted filesystem/network access, and host I²C/NVIDIA device access through
`PrivateDevices=no` and `DeviceAllow=char-i2c rw` / `char-nvidia rw`. Check
`/proc/devices` and permissions if access fails. For extra monitor-only hardening,
a `systemctl edit pinwatchd` override can clear `CapabilityBoundingSet=` and force
`--monitor-only` on `ExecStart`. The desktop companion needs only IPC group access,
not GPU permissions or capabilities. Historical restrictions do not establish
current hardware state; see the [protection policy](docs/protection.md).

## Reproducible build and editor environment

The Nix environment started from Astro’s exact lockfile. The `rust-overlay` pin
was updated to provide Rust 1.100.0; the other Nix pins and Cargo dependencies
remain unchanged. Linux targets: x86_64 and aarch64 (only x86_64 validated here).
`rust-toolchain.toml` selects **Rust 1.100.0** with clippy, rustfmt and rust-src;
it is the version authority. The flake uses
`pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml`, preserving all listed
components and adding **the same release's rust-analyzer**, rather than mixing in
a host or newer nixpkgs analyzer. Cargo's `rust-version` is an MSRV declaration,
not a separately selected compiler. Both lockfiles belong in Git.

```sh
nix develop
cargo build --locked
cargo run --locked --bin pinwatch -- --help
cargo run --locked --bin pinwatchd -- --help
# Full validation, including release binaries:
./scripts/check.sh
# Or from outside the shell:
nix develop --command ./scripts/check.sh
```

Individual checks are `cargo fmt --all -- --check`,
`cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, and
`cargo build --locked --release --bins`. `.envrc` contains `use flake`;
optionally run `direnv allow` after reviewing it. Launch your editor from that
shell or use its direnv integration; check `command -v rustc cargo-clippy rustfmt
rust-analyzer` if editor/build tools disagree. Do not substitute host `cargo-clippy`.

Enable the Astro-style pre-push hook explicitly:

```sh
git config core.hooksPath .githooks
```

It runs `nix develop --command cargo test --locked`. Nothing pushes automatically.
No CUDA toolkit, GPU, driver headers, system libdbus development package, or other
native development dependency is required. NVML is loaded dynamically through
`nvml-wrapper`; I²C ioctl handling is in `i2cdev`; D-Bus uses pure-Rust `zbus`.
Pinwatch's own library forbids unsafe code. Checked packet lengths/errors stay at
the hardware boundary. Crate versions/checksums are fixed by `Cargo.lock`.

## GPU-free demonstration

```sh
nix develop --command cargo build --locked
./scripts/demo.sh
```

The demo creates a private directory in `/tmp`, starts an active **simulated**
daemon, and streams flushed JSON. Ctrl-C stops it without touching hardware. It
retains the private directory for inspection. The fixture starts with representative
historical normal readings, then a synthetic 9.1 A overload, a lagging reading, and
recovery. Simulation changes only the mock cap. It does not load NVML or open I²C.

For a single read-only simulated snapshot:

```sh
runtime=$(mktemp -d /tmp/pinwatch-direct.XXXXXX)
./target/debug/pinwatch --simulate fixtures/overload.json \
  --lock-dir "$runtime" status --json
```

Tests exercise both binaries as subprocesses, active/dry-run mocks, IPC ownership,
slow/disconnecting clients, clean shutdown, events, and mocked notifications.
`pinwatch notify --test` is a separate, explicitly requested real-popup test; it is
never invoked by the test suite.

The optional [hardware control check](examples/hardware-control-check.rs) exercises
the real backend and reports setter outcomes and observed clocks. It requires an
explicit administrative invocation, changes GPU settings, and never restores them
automatically. It is not run by automated checks or the daemon.

## CLI and ownership

```sh
# Device discovery: daemon cache when available, otherwise read-only NVML:
pinwatch devices --json
# Snapshots and monitoring select the available source automatically:
pinwatch devices
pinwatch --uuid GPU-your-uuid status --json
pinwatch --index 0 status
pinwatch watch
pinwatch watch --json
# Desktop-session companion (unprivileged):
pinwatch notify
```

Human output includes all six channels in volts, amps and watts, board power,
connector total, configured cap, separate power/current balance ratios, freshness
and protection status. See [example output](examples/status.txt),
[JSON snapshot](examples/telemetry.json), and [CLI help](docs/cli-help.txt).
Diagnostics are on stderr; JSON stdout has one complete, promptly flushed object
per line and no ANSI codes. `status`, `watch`, and `devices` prefer the daemon.
If its socket is absent or refuses connections, they fall back to read-only local
access. Permission errors, protocol errors and timeouts are reported rather than
hidden by fallback. Source changes are reported on stderr; local frames identify
`daemon_instance = "direct-read-only"` and always have `protection.effective=false`.
There is no `--direct` option.

`watch` switches to local monitoring if the daemon disconnects and hands polling
back when it returns. It checks for the daemon roughly every 200 ms between local
polls, dropping its GPU locks before waiting for daemon telemetry. Both sides allow
up to six seconds for ownership handoff, then report a conflicting poller. A blocked
hardware call may delay handoff. If fallback lacks device/lock permissions, the
command exits with an error; UI consumers must mark data unavailable on exit.
`notify` remains daemon-only and handles its own IPC reconnection.

The daemon normally owns polling and shares cached frames with all CLI/Quickshell
clients. Local fallback is always **read-only**, needs device permissions,
and must hold the same per-UUID exclusive advisory lock in `/run/pinwatch` as the
daemon. Real-hardware lock-directory overrides are rejected. Multiple Pinwatch
pollers cannot coexist for one UUID. Never remove live lock files/directories;
locks deliberately persist across exits. This coordinates Pinwatch processes,
not `sus`, i2cdetect, or unrelated tools: stop other sensor pollers yourself.

Only `i2c-N` adapters directly under the GPU's PCI sysfs directory are candidates
("PCI-local"). `pinwatch devices` lists every host adapter with its bus number, name
and locality, but other adapters, such as the motherboard SMBus carrying RAM SPD
EEPROMs, are never opened. A GPU with one adapter is selected automatically. None
gives an error; **multiple adapters require an exact adapter name in `[adapters]`**.
Names are resolved again on every poll, so bus renumbering is followed, and the
name is rechecked after opening the device. No guessing, bus scanning, or sensor
register writes are performed. Read-only I²C access still needs read/write open
permission for the kernel ioctl interface. Explicit fallback selection:

```sh
# Example only: choose the adapter from known hardware/reference information.
# The daemon must be stopped and /run/pinwatch must exist with safe permissions.
sudo pinwatch --uuid GPU-your-uuid --adapter "NVIDIA i2c adapter 1 at 1:00.0" status
```

Local fallback reads `/etc/pinwatch/pinwatch.toml` when present, including its
`gpu_uuid`, `[adapters]` mappings, polling/freshness settings and NVML path. With
the mapping configured, simply run `pinwatch status` or `pinwatch watch` regardless
of whether the daemon is running. `--config /path/to/pinwatch.toml`, `--adapter`,
`--nvml-library`, and `--lock-dir` affect local fallback only; daemon-backed reads
use the daemon's settings. `--uuid` / `--index` filter either source and override
local configuration selection. Local monitoring remains read-only even if the
file says `mode = "active"`.

An absent default config uses built-in defaults; unreadable/invalid files and
explicitly requested missing files produce errors when fallback is needed. The
CLI does not need to read local config when using the daemon. `--simulate` forces
local simulation, bypassing the daemon and default config for reproducible fixture
runs (an explicit `--config` is still honored).

Do not use `i2cdetect` or sweep adapters to discover this sensor. The original
project picks the lowest-numbered PCI-local adapter. On the tested ROG Astral the
sensor answered on "NVIDIA i2c adapter 1" (verified by direct read; adapter 2
returned `EIO`). Its bus number was i2c-1 when the NVIDIA modules loaded from the
initramfs and i2c-4 when they loaded later from the root filesystem. That is
reference evidence for this model, not proof for every installation, so Pinwatch
still does not choose among several adapters by itself.

## NVML on Arch with Nix

The loader tries `libnvidia-ml.so.1`, then Arch's
`/usr/lib/libnvidia-ml.so.1`, then `/run/opengl-driver/lib/libnvidia-ml.so.1`
for NixOS compatibility. A configured `nvml_library` (CLI `--nvml-library`)
replaces that search; use only a trusted administrator-controlled library path.
The daemon does not consult a user-provided environment override.

On this Arch host, `/usr/lib/libnvidia-ml.so.1` resolves to
`libnvidia-ml.so.620.70.06`. A Nix-built binary successfully loaded it and queried
the ASUS Astral UUID/PCI location, real power constraints (400–600 W), and minimum
clock capabilities (180/405 MHz). No GPU power/clock setter or I²C read was needed
for that check. Other hosts can have different runtime driver/dependency ABI
requirements; inspect the loader's stderr, library symlink, and `ldd` output.
Do not globally set `LD_LIBRARY_PATH=/usr/lib` inside Nix to solve this: that can
replace unrelated Nix libraries. Builds and simulated tests never need NVML.

## Quickshell / other clients

Use `pinwatch watch --json` as a `Process` with a line parser. Parse each object,
select by `device.gpu_uuid`, display all six channels, honor nulls/freshness, and
mark data unavailable/restart on process exit. The [versioned protocol and short
consumption recipe](docs/protocol.md) cover fields, units, event replay, and bounds.
No Quickshell configuration or widget is included or changed.

## Troubleshooting and limits

- **NVML missing / initialization failed:** check the dynamic library path, driver
  installation/module, and `/dev/nvidia*` permissions. Simulations remain usable.
- **No sensor / ambiguous adapters:** check `i2c-dev`, PCI IDs and the
  `[adapters]` name against `pinwatch devices`.
- **NVML "internal driver error" when started at boot:** systemd resolves
  `DeviceAllow=char-nvidia` only when the unit starts. The packaged unit therefore
  loads the NVIDIA module first (`Wants=`/`After=modprobe@nvidia.service`), which
  matters when the module is not in the initramfs. Keep that ordering in local
  overrides; a manual `systemctl restart` also re-resolves device access.
  Unsupported models stay unsupported even if NVML can report board power.
- **Permission denied opening I²C:** check device open permissions and systemd
  DeviceAllow names. A notification companion does not need those permissions.
- **Another instance owns device/socket:** use cached IPC, stop the other poller,
  or wait for it to exit. Do not delete lock files to bypass ownership.
- **Runtime directory absent:** start the packaged `pinwatchd.service` to create
  it. The directory is preserved when the service stops, allowing direct monitoring.
  A private writable runtime override is supported only for simulation.
- **Degraded / armed_unverified:** inspect read errors and control capabilities.
  Query support does not establish write permission. Dry-run is not protection;
  real power-cap readback has been tested, but the minimum-clock requests did not
  reach their targets on the tested setup; see the [known limitation](docs/protection.md#verified-hardware-controls-and-remaining-limitation).
- **No desktop popup:** check companion stderr/user journal, socket group/session
  membership, session bus ownership, notification service and shell DND. It does
  not indicate whether GPU protection succeeded. Use system journal and telemetry.
- **Stale data / lost GPU / blocked driver:** no telemetry-loss cap is guessed.
  Cached age increases and protection is degraded. See the policy's failure and
  restart behavior; software is not a hardware interlock.

Hardware-independent tests verify policy and protocol behavior. Explicit idle
hardware checks verified a real cap reduction from 600 W to 550 W under the
daemon's service restrictions. Both clock setters were acknowledged, but observed
clocks did not reach the requested 180/405 MHz limits; that fallback is not verified
effective on this setup. Fresh clock-response checks now expose this as degraded
protection. No stress test or real overload response was tested. Desktop
presentation and aarch64 remain unvalidated. See the [hardware findings](docs/protection.md#verified-hardware-controls-and-remaining-limitation).

## Design and references

`backend` owns NVML/simulation; `sensor` decodes/discovers/reads; `model` defines the
JSON contract; `policy` decides and executes via a mockable trait; `daemon` owns
polling/history; `ipc` handles bounded read-only transport; `notify` maps events to
session notifications. No speculative multi-vendor framework or extra workspace
crates are needed. The reference repositories were inspected read-only.

Primary API references used during implementation:

- [nvml-wrapper](https://docs.rs/nvml-wrapper/0.12.1/nvml_wrapper/) (also inspected the locked crate source/API docs)
- [i2cdev I2CDevice](https://docs.rs/i2cdev/0.6.2/i2cdev/core/trait.I2CDevice.html)
- [Linux I²C block transaction semantics](https://docs.kernel.org/i2c/smbus-protocol.html#i2c-block-transactions)
- [zbus](https://docs.rs/zbus/5.19.0/zbus/)
- [Freedesktop notifications](https://specifications.freedesktop.org/notification/latest-single/)
- [Quickshell NotificationServer](https://quickshell.org/docs/v0.2.1/types/Quickshell.Services.Notifications/NotificationServer/)

Hardware IDs, model mapping, register layout, and original current-triggered policy
come from Jan Provaznik's local `sus` source and its listed contributors/references.
The local current-display addition was included in the inspection. The Rust source
is a new implementation; `sus` and Astro were not modified.
