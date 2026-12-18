# Betty

Card offload and sorting for photographers and filmmakers.

Insert a card, pick it, choose where it goes, copy. Every file is verified by checksum, the card is never modified, and sorting stays optional.

**Status:** early development. macOS first, Windows next.

## Principles

- The card is read-only. Betty never writes, renames or deletes anything on it.
- Every copy is verified (xxHash64) and reported.
- Automation suggests, the user decides. Undo everything, or clear and start over.
- Few features, done well.

## Layout

| Path | What |
| --- | --- |
| `crates/betty-core` | Engine: state and named commands. Any interface drives Betty through them. |
| `crates/betty-structure` | Folder tree, routing rules, undo / redo / clear. |
| `crates/betty-detect` | Card detection and read-only scan. |
| `crates/betty-media` | Media kinds (photo, video, audio, sidecar). |
| `crates/betty-play` | Playback: Betty's FFmpeg, stream info, light preview stream, hover strips. |
| `scripts/ffmpeg.sh` | Builds Betty's small FFmpeg (only the codecs Betty reads), bundled with the app. |
| `app/` | Desktop app: Tauri 2 shell and Svelte interface. The interface is a skin: all logic lives in the engine. |

## Develop

Needs Rust (stable), Node 22 and pnpm.

```sh
scripts/ffmpeg.sh mac                        # once: Betty's FFmpeg (or linux / windows)
cargo test --workspace --exclude betty-app   # engine tests
cd app && pnpm install && pnpm tauri dev     # run the app
```

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). The bundled FFmpeg is built from
[FFmpeg](https://ffmpeg.org) sources (LGPL; GPL with x264 on Windows) by `scripts/ffmpeg.sh`.
