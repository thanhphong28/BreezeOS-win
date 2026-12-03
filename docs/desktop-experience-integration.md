# Desktop experience integration

Independent BreezeOS implementation; no WacOS code, shaders or icon assets are
included. The reference checkout and local build tools are ignored by Git.

## Implemented

| Area | Behavior |
| --- | --- |
| Appearance | Clear/Frosted Liquid Glass selector using the existing live compositor; more restrained RGB dispersion. Existing ordinary materials remain selectable. |
| Settings | Wider sidebar/content layout, constrained to available monitor space; Energy, Screen Saver, Windows Hello & Password, and Applications pages. |
| Control Center | Shorter opening transition with less scaling and no opening overshoot. |
| Launchpad | Smaller full-screen zoom; closing starts from the current presentation value when interrupted. |
| Window effects | Less aggressive open/close scaling; more Genie keyframes and exact-size endpoint slices. |
| Background applications | Scrollable icon/name/PID list. Graceful close validates process identity and never silently terminates a process. |
| Dock menu | Window selection, minimize all windows, open file location, existing pin and custom icon actions. |
| Notes | Separate native window; multiple UTF-8 notes, autosave, atomic replacement, external-edit conflict detection and explicit reload. |
| Activity Monitor | Read-only process list, CPU normalized across machine cores and working-set memory, refreshed every two seconds off the UI thread. |
| Built-in icons | Original Notes and Activity Monitor icons; the existing Default/Dark/Clear/Tinted styling pipeline remains in use. |
| Notifications | Recent notifications captured during this shell session; clear local history, open the originating application, or open the complete Windows notification center. |
| Energy | Real Windows power-plan selection, API errors and read-back verification. OEM plans are not overwritten or fabricated. |
| Screen Saver | Read/apply enabled state and timeout using Windows APIs; native dialog for installed screen savers and lock-on-resume policy. |
| Sign-in | Opens Windows Hello/PIN/password enrollment settings. Credentials and biometric enrollment remain in Windows. |

Notes and Activity Monitor are available from Launchpad or Settings → Applications.
They can also be launched with `breezeos.exe --notes` and
`breezeos.exe --activity-monitor`. Notes are stored under
`%APPDATA%\BreezeOS\notes` (or `NACRE_CONFIG_DIR\notes`). Companion windows have
separate Dock identities despite sharing the shell executable.

## Verification and limits

- `cargo test --workspace` exercises persistence/conflict handling, companion
  identities, process sampling, Genie geometry and actual compositor shader creation.
- `cargo build -p nacre-app` creates `target/debug/breezeos.exe`.
- `cargo build --profile fast --workspace` produces the optimized app and recovery
  guard together under `target/fast/`. Keep `breezeos.exe` and
  `breezeos-guard.exe` in the same directory.
- No system power plan, screen-saver policy, password or biometric setting is
  changed by the tests.
- A successful build or shader test does not establish frame pacing or visual
  equivalence to WacOS. The computer-use host was unavailable during this session,
  so live visual review remains outstanding.
- The companion apps currently use native Windows controls. They do not reproduce
  WacOS's complete Notes editor or Activity Monitor tabs/charts.
- Notifications show recent session history, not a replacement for the complete
  Windows archive or notification-specific activation actions. Availability still
  depends on Windows granting the existing listener access.
- This does not import WacOS's full icon packs or reproduce its Settings design
  pixel for pixel. Windows Hello requires compatible Windows hardware and policy.

## Remaining interactive checks

Check light/dark appearance and 100/125/150% DPI; open/close Control Center and
Launchpad rapidly; minimize/restore on multiple monitors; scroll the tray list;
create/edit/reload/reopen notes; confirm process CPU/memory changes; and exercise
Energy/Screen Saver on supported hardware. Keep reduced motion, remote desktop,
battery saver and disabled transparency in the verification matrix.
