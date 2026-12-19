# Vision

**Browse everything. Preview anything. Stay in the terminal.**

A person with folders full of video should be able to move through them as fast as Broot moves through text files, and see what each file is without opening it.

## Who does what

| Broot keeps | Afterglow adds |
|---|---|
| Navigation, search, file operations | Video thumbnails, contact sheets, filmstrips |
| Git integration, disk usage | Timeline scrubbing and media details |
| The terminal: input, drawing, layout | Playback through mpv, resume progress, watched marks |
| Text, image, hex, diff and folder previews | A media cache that survives restarts |

## What it should feel like

- One program with one preview panel. Never two interfaces taking turns with the terminal.
- Moving the selection is always instant. A preview arrives when it is ready, or not at all if you have moved on.
- Everything that is not media behaves exactly as in Broot.
- Network folders are treated gently: nothing is read until a file is selected.

## What it is not

- Not a replacement for FVM, which stays an independent program.
- Not a video player: playback is mpv's job.
- Not a media library: no indexing of whole drives in the background.

## Names

The project is **Afterglow**, the proposed command is `aglow`, and the first milestone release is `v0.1.0`, "First Light".
Until the rename is approved, the program built here is still called `broot` (see [DECISIONS](DECISIONS.md)).
