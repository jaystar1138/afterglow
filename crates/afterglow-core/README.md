# Preview application core

Use this crate to prototype preview behavior without linking Broot. A frontend owns input, navigation, file actions, layout and drawing. The media engine owns the worker and extraction.

1. Register the event-loop wake callback on the media engine once.
2. Use `PreviewSession::select` when a video is selected. If it returns `None`, use the frontend's normal fallback. Drop the old session when switching files or closing the preview.
3. On a wake, call `poll` with the current time and a conversion from the decoded thumbnail to the frontend's frame type. The conversion runs once per new picture. A frontend can keep the thumbnail itself or map it into a renderer-specific object.
4. Draw from `frame`, `failure` or the loading state. Use `refresh` for same-file changes. An unchanged result preserves the existing frame. The core coalesces repeated refreshes during work and applies the retry delay from the observed failure. A change which arrives inside the retry window is remembered, not dropped. The engine calls the registered waker when the window ends, so a frontend needs no timer of its own: its next draw calls `poll`, which starts the retry. Change the delay with `set_retry_after` right after `select`.

For fast iterations in the development container run
`cargo test --locked -p afterglow-core`. The retry policy has its own tests in [tests/retry.rs](tests/retry.rs). The [headless client](tests/session.rs)
uses a synthetic source and injected timestamps, without ffmpeg, a display or a ten-second sleep. Run the workspace tests and real terminal checks before accepting frontend changes.
