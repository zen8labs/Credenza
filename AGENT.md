# AGENT.md

Operating manual for any coding agent working in this repository. Read this
**first, in full**, before writing code or making a design decision. Its purpose
is to make every agent's behaviour and judgement converge on one consistent
shape for the project. This project is built almost entirely by coding agents,
so this file is the source of truth for *how* we work — not just *what* we build.

> Format follows the community `AGENTS.md` convention. `CLAUDE.md` and other
> tool-specific entry points only point here.

## Precedence

When guidance conflicts, follow this order:

1. The human maintainer's explicit instruction in the current task.
2. This file (`AGENT.md`) — the non-negotiable invariants below.
3. The `mindset` skill (`.claude/skills/mindset`) — how to reason and decide.
4. Your own defaults.

If a task asks you to break an invariant in section "Non-negotiable
invariants", **stop and ask** instead of complying.

## What we are building

**Credenza**, which the code and these documents call **Hub** for short (ADR-0070). Whatever a user can
see says Credenza.

A unified entertainment **launcher** in Rust for retro gaming, video, music,
comics and photos, built controller-first for a 10-foot UI. Its job is to **browse a content
library and hand off to the right player**. **All five content types run as
external child processes (ADR-0014):** games → external **RetroArch**, video →
external **mpv** (third-party); music → a first-party **music-player**, comics → a
first-party **comic-reader**, photos → a first-party **photo-viewer** (apps we ship in this workspace but run as
independent processes, launched like RetroArch/mpv). Hub renders no content
itself. Target: Linux amd64, released as a Flatpak for Bazzite (ADR-0043), and as an
image of a whole machine that boots straight into it, without a desktop (ADR-0098,
ADR-0103). Windows amd64 is paused, and macOS is not supported.

The value is **not** emulating a console or decoding video — mature apps already
do that, with process isolation for free. It is a fast, consistent, skinnable
**frontend + library + handoff orchestration** that unifies heterogeneous content
behind one controller-driven UI. (ADR-0012)

## Non-negotiable invariants

These are project laws. Do not violate them without explicit human approval.

1. **Launcher, not a platform.** Hub browses a library and hands off; it renders
   no content. Games → external **RetroArch**, in a build that comes with Hub and that Hub
   configures, or an emulator that Hub installed or the user added; a game for the PC is a program that
   the user added, and is run directly (ADR-0079, ADR-0089); video → external **mpv** (third-party); music → first-party **music-player**, comics → first-party
   **comic-reader**, photos → first-party **photo-viewer** (ADR-0114) — all launched and supervised as child processes. So is the first-party **file-explorer**, a
   tool for the files of the user and no type of content (ADR-0074), and the third-party **Chromium** that Hub
   installs, a tool for the web (ADR-0083). Without a desktop, Hub is the session of the machine
   (ADR-0092): it sets up keyboard, mouse, gamepads, sound, network, Bluetooth and the display through the
   services of the system, and can turn the machine off. It is no desktop: everything beyond that needs
   explicit human approval. Hub never
   embeds, wraps, or reimplements a player. The script it passes to mpv draws the
   controls over a video and keeps the position; playing is all done by mpv, and the script
   only gives it commands. (ADR-0012, ADR-0014, ADR-0039, ADR-0040, ADR-0041, ADR-0079, ADR-0083, ADR-0089, ADR-0092)
2. **Handoff is sequential and total — except background audio.** While a game or
   video child runs, it owns the display, input and audio; Hub releases input and
   audio, stays behind it with a question that can stop it, and
   regains control only when the child exits (ADR-0035). Hub reads gamepads meanwhile for
   nothing but combinations with Select: with West it takes a picture of the screen and with
   North it begins or ends a video (ADR-0064); with Start, pressed twice, it ends the player, any of
   them: that is asked to exit, and killed if it does not, as one that hangs cannot see to it itself
   (ADR-0080).
   The **sole exception (ADR-0014)** is
   the `music-player`, which may run in the **background** concurrently with the
   Hub frontend (mini-player, controlled over `hub-pipe`, ADR-0038, ADR-0076); a game/video handoff still claims
   the audio device and pauses it.
   **The overlay (ADR-0084)** is a window of Hub's own above the player, which is set aside
   meanwhile: a game is held, a video pauses, and our programs leave the gamepad alone.
   **All of it is on the screen of the first-party `hub-compositor` (ADR-0088, ADR-0090, ADR-0091)**, which is there for as long as Hub is. It shows
   the window of Hub, and the finished frames of a player where Hub says, with Hub's own windows around and over them. Hub reads there which buttons are
   pressed, to show them, and keeps none. The compositor neither emulates nor decodes. Nothing is
   injected into a player, and no button is kept from one that runs. (ADR-0012, ADR-0014)
3. **No in-app content engines.** Hub decodes and renders no content: comics,
   music and photos run in the **first-party standalone apps** (`comic-reader`,
   `music-player`, `photo-viewer`), launched and supervised like any external player. Hub keeps
   only a small UI-sound path, and shows **artwork**: image files (covers,
   backdrops) that describe content and are part of the UI (ADR-0018). Pages of a
   comic and pictures inside a media file are content. The cover of a comic is its first page,
   which the `comic-reader` writes to an image file; Hub opens no comic for it (ADR-0036).
   The same goes for photos: the `photo-viewer` makes the small pictures of them that Hub shows, and Hub
   itself only reads when they were taken (ADR-0115).
   Pictures of the screen are image files as well, which Hub shows like artwork (ADR-0042). Hub
   records its screen, whatever shows on it, with `hub-recorder`, which has the frames from the `hub-compositor` and asks
   nobody else (ADR-0091); videos of it play in mpv, and
   nothing in Hub decodes them (ADR-0064).
   Adding content rendering into the Hub process needs
   explicit human approval. (ADR-0014, ADR-0018)
4. **UI is data, not code.** Screens/skins/themes are `.slint` loaded at runtime
   via `slint_interpreter` and must be hot-reloadable. Themes ship as versioned
   `.zip` **packages** (`.slint` + assets + manifest) loaded into a bounded set of
   themed surfaces; an incompatible or broken package falls back to the built-in
   theme, never crashes the shell. Do not hard-code layout or theme in Rust when
   it belongs in a `.slint`/theme asset. Each content type
   has its own theme, which is for the pages of that type only: the shell (tabs, Home, Settings,
   filter, search, dialogs) is Hub's, fixed, and takes nothing from a theme. What of it is over a page
   with a theme is of glass (`shell-glass.slint`), so that it goes with any. Users change the fields
   that a theme marks as `configurable`, in Settings. One exception: the backdrops of the themes that come with Hub
   also exist as shaders in `hub-shader`, with their `backdrop.slint` as the fallback.
   Change both together. (ADR-0006, ADR-0007, ADR-0016, ADR-0019, ADR-0022, ADR-0032, ADR-0045)
5. **Slint presents the UI.** The frontend is a single Slint window using Slint's
   standard renderer. Do **not** build a custom wgpu compositor for it and do **not**
   depend on the `wgpu` crate directly. The `hub-compositor` is no part of the frontend: it only
   places finished windows, that of Hub among them, in a window of the desktop or on the screen itself, and gives them to be
   recorded (ADR-0088, ADR-0091, ADR-0092). Below the scene, and only there, `hub-shader`
   draws the backdrop with OpenGL, through Slint's rendering notifier. All GLSL, OpenGL
   and `unsafe` for it stays in that crate. The `music-player` uses it too, for what moves with
   the music. (ADR-0012, ADR-0032, ADR-0038)
6. **Hot loops are threads, not async.** Audio decode/mix (in the `music-player`,
   on the threads of GStreamer) and any real-time loop run on dedicated threads; `tokio`/async is for I/O only
   (disk scan, metadata, network, spawning and supervising child processes).
7. **English only in source.** All identifiers, code comments, commit messages,
   log messages, doc comments, and test names are in English. (ADR-0009)
   (The `mindset` skill is the maintainer's own asset and stays as authored. Texts of
   the interface go in `hub-core/src/language/`, one file per language, and nowhere
   else: ADR-0026. The `comic-reader`, the `music-player`, the `photo-viewer` and the `file-explorer` have their own in `src/texts.rs`.)

## Tech stack (pinned direction)

| Concern        | Choice                                               |
|----------------|------------------------------------------------------|
| Language       | Rust, latest stable, edition 2024                    |
| UI engine      | Slint (`~1.19`) + `slint_interpreter` for runtime skins; Slint's standard renderer presents the window |
| Backdrops      | `hub-shader`: GLSL on `glow`, drawings by `resvg`, below the Slint scene; the theme's `backdrop.slint` where that is not possible (ADR-0032) |
| Games          | **External RetroArch** (child process), built from `vendor/retroarch` with cores and shaders in fixed versions, SDL2 for gamepads; and emulators that Hub installs or the user adds (ADR-0041); programs of the user, run directly (ADR-0079) |
| The screen     | `hub-compositor`: one Wayland compositor on `smithay` in a window of the desktop (`winit`, OpenGL), or on the screen itself (DRM, GBM, `libseat`, `libinput`; not in the Flatpak), without X11, for Hub and all that it opens; started first & supervised like a player (ADR-0088, ADR-0091, ADR-0092) |
| Installing emulators | `hub-installer`: fixed versions, checked by SHA-256, on threads of its own; files come through the `Downloads` port, which the host has on `ureq` (ADR-0081, ADR-0082) |
| Video          | **External mpv** (child process), with a Lua script for the controls (ADR-0039, ADR-0040) |
| Comics         | **First-party external app** `comic-reader`: `zip`, `image` (JPEG, PNG, WebP), `fast_image_resize`; its interface is compiled in with `slint-build`; launched & supervised like a player (ADR-0014, ADR-0036) |
| Music          | **First-party external app** `music-player`: GStreamer (`gstreamer`, `playbin3`), `realfft` and `hub-shader` for what moves with the music, `lofty` for tags, `zbus` for MPRIS, which is for the desktop and not for Hub (ADR-0076); goes on in the background; launched & supervised like a player (ADR-0014, ADR-0038) |
| Photos         | **First-party external app** `photo-viewer`: `image` (JPEG, PNG, WebP), `libheif-rs` (HEIC, AVIF), `moxcms` for colors, `kamadak-exif`; makes the small pictures as well; its interface is compiled in with `slint-build`; launched & supervised like a player (ADR-0114) |
| Files          | **First-party external app** `file-explorer`: `std::fs` on a thread, `gio` for the trash and for opening files; its interface is compiled in with `slint-build`; launched & supervised like a player (ADR-0074) |
| Browser        | **External Chromium** (child process): the newest ungoogled-chromium, which `hub-browser` finds, installs, updates and opens, checked by the SHA-256 that GitHub has (ADR-0083) |
| Programs of ours | `hub-pipe`: lines of JSON-RPC 2.0 over the standard input and output of what Hub starts, described once for both sides; for the `comic-reader`, the `music-player`, the `photo-viewer`, the `file-explorer` and the `hub-compositor` (ADR-0075, ADR-0076, ADR-0088, `crates/hub-pipe/README.md`) |
| Library scan   | `hub-library`: `lofty` (audio tags), `quick-xml`, `zip`, `serde_json`, `kamadak-exif`; one background thread, no cache (ADR-0017) but for the dates of photos (ADR-0115) |
| Storage        | One data folder (`CREDENZA_DATA_DIR`, or the platform's default) with one SQLite database, `hub-store` on `rusqlite` (ADR-0029) |
| Artwork        | `image` (JPEG/PNG, the decoder Slint uses): decoded and scaled on worker threads, bounded in-memory cache (ADR-0018) |
| Online metadata | `hub-metadata`, off by default: libretro database and thumbnails, MusicBrainz + Cover Art Archive, TVmaze, TMDB, Comic Vine, RAWG (ratings of games); blocking `ureq` on background threads, answers kept in the database (ADR-0018, ADR-0024) |
| Audio          | `cpal` — UI sounds in Hub; music audio lives in `music-player` |
| Supervision    | `hub-supervisor`: transient systemd user unit over `zbus` (primary) + process-group fallback (ADR-0035); in a Flatpak what comes with Hub is a process group in the sandbox, and a program of the system (`LaunchPlan::of_system`) a unit outside (ADR-0072); per-player control: `hub-pipe` for the `music-player` and the `comic-reader` (ADR-0075, ADR-0076), listening to mpv over JSON-IPC (ADR-0039). RetroArch needs none (ADR-0041) |
| Command line   | `hub-desktop` is also the command that sets and controls Hub: over D-Bus (`zbus`) if it runs, on the database otherwise; every setting has a name in `config.rs` (ADR-0069, `wiki/Command-Line.md`) |
| Theming        | `.zip` theme packages; Hub's shell and the theme's surfaces compiled together at runtime by `slint_interpreter` one theme per content type; fields users can change are to be built (ADR-0016, ADR-0019, ADR-0022, ADR-0045; made with `hub-desktop theme`, ADR-0027; `wiki/Making-a-Theme.md`) |
| Screen         | Full screen by default; laid out for 1280x720 and scaled to the screen with Slint's scale factor (ADR-0028) |
| Startup        | A boot screen, `boot.slint`, while themes compile and the library is scanned (ADR-0023) |
| Input          | `hub-input`: gamepads through SDL3 (`sdl3`, built from source, static) with the community mapping database; keyboard and mouse as Slint reports them. One combo at a time, a gamepad first (ADR-0033). The `hub-compositor` reads keys by a layout of XKB and sets up mice through libinput, as Hub tells it (ADR-0093) |
| Sound of the system | `hub-audio`: devices, volume and microphones through `libpulse` (`libpulse-binding`), which PipeWire answers; on a thread of its own. The sounds of Hub itself are SDL3 (ADR-0094) |
| Network, Bluetooth, drives | `hub-netmgr`: NetworkManager, BlueZ and UDisks over `zbus`, each on a thread of its own; they do the work and keep what they know (ADR-0095, ADR-0100) |
| Displays | The `hub-compositor` chooses the display and its mode from what Hub tells it was chosen (ADR-0096), and has it wait for frames (ADR-0111) or show HDR (ADR-0112) while something plays; the page is in `hub-core/src/settings/display.rs` |
| Turning off    | `hub-desktop/src/power.rs`: logind over `zbus`, only without a desktop (ADR-0097) |
| Screen capture | `hub-recorder`: `ext-image-copy-capture` from the `hub-compositor` (`wayland-client`), GStreamer (`gstreamer`, `appsrc`), H.264 by the graphics card (NVENC, VA-API), in threads of Hub (ADR-0064, ADR-0091) |
| Async I/O      | `tokio` (I/O only)                                    |
| Errors         | `thiserror` in libraries, `anyhow` in the binary      |
| Logging        | `tracing`                                             |
| Scripting      | Lua (`mlua`) — deferred; WASM later                   |

## Commands


```sh
make                # list all commands
make build          # build everything
make run            # run the app in a window; ARGS="..." adds options
make fmt            # format
make check          # format check, clippy in a container, all tests
make test P=hub-core                # the tests of one crate
cargo run -p hub-desktop -- theme   # commands for making themes (wiki/Making-a-Theme.md)
```

Before committing, `make check` must pass, with zero warnings.
A new target only calls cargo or a script: what is worked out belongs in the script.

## Verify before reporting

Never report a change as working from the code alone. Before telling the
maintainer that a user-visible change is done, verify it **twice** — the code
*and* the actual running app — using the built-in devtools, and say what you
checked.

1. **Code:** `cargo build`, `cargo clippy` (zero warnings), and `cargo test` all
   green.
2. **Running app:** run it in the virtual machine of `scripts/vm`, and nowhere else (`scripts/vm/trial.sh`,
   [`DEVELOPMENT.md`](./DEVELOPMENT.md) section 2), full screen and decorated, observe the real behaviour,
   and capture evidence — a screenshot of the UI and/or the relevant `tracing`
   logs. For a handoff change, confirm the child player (RetroArch/mpv) actually
   launched and that Hub regained control cleanly on exit. Do not trust
   "it compiled".

`pad-test` (ADR-0107) presses buttons that every open program sees. Agents run it in the virtual machine
only; on a real machine the maintainer runs it.

State plainly what you verified and how (which command, which screenshot or log).
If you could not run or capture it, say so explicitly — never imply a visual or
runtime result you did not observe.

## Coding conventions

- **Formatting/lint:** `rustfmt` default config; `clippy` with `-D warnings`.
- **Error handling:** no `unwrap()`/`expect()`/`panic!` in library code paths —
  return `Result`. `unwrap` is allowed only in tests and in truly unreachable
  invariants documented with a comment.
- **Boundaries first (ports & adapters, ADR-0013):** define the `trait` (port)
  before the implementation. `hub-core` depends only on `hub-traits`; the library, metadata,
  players and display build on both (ADR-0044); concrete platform code (Slint, SDL, processes)
  lives in an adapter crate (`hub-display`, `hub-supervisor`, ...) behind a port. Never make `hub-core`
  depend on a platform crate or an adapter — the dependency arrow points toward
  the core.
- **A crate needs a reason (ADR-0044):** it keeps a heavy or platform library in one place, it is a
  program or shared by several, or the compiler has to enforce the direction of a dependency.
- **The host only connects (ADR-0044):** `hub-desktop` opens the parts, passes events between them and
  decides who has the screen, input and sound. Work of its own goes in the part it belongs to.
- **No speculative abstraction (YAGNI):** introduce an abstraction only when
  there are at least two real uses. Prefer flat over nested, few moving parts.
- **No superfluous text on screen:** Hub is a dedicated 10-foot app. No button hints,
  explanatory notes, idle status or technical details, least of all in small type. Show
  content, names, values, and errors the user must act on; explain the rest in docs.
- **Determinism:** prefer stateless, idempotent, side-effect-free functions,
  especially in the library-query and handoff command-building paths.
- **Single source of truth:** config and shared state live in exactly one place.

## How to make decisions

Run the task through the `mindset` skill before locking a solution. In short:
be skeptical and seek evidence, model the problem, find the right boundaries,
prefer the simple/safe/predictable/legible option, and keep feedback loops short.
Priority when principles clash: **Correct & Safe → Clear → Simple → Fast.**

## Commit & PR conventions

- **Conventional Commits**: `feat:`, `fix:`, `refactor:`, `docs:`, `chore:`,
  `test:`, `perf:`, `build:`, `ci:`. Scope optional, e.g. `feat(handoff): …`.
- Small, reviewable, buildable commits. Each commit should keep `cargo build`,
  `clippy`, and `test` green.
- AI-authored commits end with a co-author trailer, e.g.
  `Co-Authored-By: Claude <noreply@anthropic.com>`.
- PR descriptions state what changed and why, and link the relevant ADR(s).
- A pull request is reviewed and merged by a human. **Agents never merge their own work.**

## Do not

- Embed, wrap, or reimplement a player — hand off to external players (RetroArch,
  mpv, and the first-party `music-player`/`comic-reader`/`photo-viewer`). (ADR-0012, ADR-0014)
- Draw the UI with a compositor of our own or depend on the `wgpu` crate directly — Slint
  presents the UI. The `hub-compositor` draws nothing of it: it places windows. (ADR-0012, ADR-0088, ADR-0091)
- Render or decode content inside the Hub process — comics, music and photos run in the
  first-party external apps; hand off and supervise. (ADR-0014)
- Run audio decode/mix on async tasks instead of dedicated threads.
- Hard-code UI layout/theme in Rust that belongs in a `.slint`/theme asset.
- Write any non-English text in source, comments, logs, or commits.
- Add an abstraction, dependency, or config source without a concrete need.

## Pointers

- `.claude/skills/mindset` — the reasoning/decision principles.
- `wiki/` — the guides for users, published as the GitHub wiki. What changes for users changes there in the same commit; the rules are in
  `DEVELOPMENT.md`, *The wiki*.
