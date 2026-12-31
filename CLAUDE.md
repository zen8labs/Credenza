# CLAUDE.md

This project's agent guidance lives in **[`AGENT.md`](./AGENT.md)** (community
`AGENTS.md` format). Read it in full before writing code or making a design
decision — it defines the non-negotiable invariants, the tech stack, the
commands, and the conventions for this repository.

The product is **Credenza**; code, comments and ADRs call it **Hub** (ADR-0070).

Also relevant:

- **[`DEVELOPMENT.md`](./DEVELOPMENT.md)** — environment setup, architecture, and
  the Architecture Decision Records (ADRs).
- **`.claude/skills/mindset`** — the reasoning and decision-making principles to
  apply before locking any non-trivial solution.

Quick reminders (full detail in `AGENT.md`):

- All source, comments, logs, and commit messages are in **English**.
- Hub is a **launcher** and renders no content: **all five** types hand off to external processes — games → **RetroArch**, video → **mpv** (third-party); music → first-party **music-player**, comics → first-party **comic-reader**, photos → first-party **photo-viewer**, launched & supervised like players. (ADR-0012, ADR-0014)
- The first-party `hub-compositor` shows games and videos in the part of the screen that Hub chooses, with what Hub designs around them. It emulates and decodes nothing. (ADR-0088, ADR-0090)
- Music is the one background exception: it may play while browsing (mini-player, over `hub-pipe`); game/video handoff stays total. (ADR-0014, ADR-0076)
- Slint presents the UI with its **standard renderer** — no custom wgpu compositor, no direct `wgpu` dependency. Themes are `.zip` packages loaded at runtime into a bounded set of surfaces, with built-in fallback. (ADR-0012, ADR-0016, ADR-0019)
- **No embedded emulator, video/image decoder or audio engine in Hub** — hand off and supervise (RetroArch, mpv, music-player, comic-reader, photo-viewer). Cover and backdrop image files are UI artwork, not content. (ADR-0014, ADR-0018)
- Run `cargo fmt`, `cargo clippy -- -D warnings`, and `cargo test` before committing.
