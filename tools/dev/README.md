# Dev scripts: whole routines in one call

For agents (and people) working on Kinema: each script replaces a routine that used to be several
separate commands. They only read, build, test and render; none of them push, delete project files
or contact anything but the render server named in `~/.kinema/remote.env`.

| Script | Replaces | Use |
| --- | --- | --- |
| `tools/dev/check.sh [--ts] [--quick] [-p crate]` | build, test, clippy, skills vet and reading their output | Rebuilds `kin` first (cargo test does not), prints one line per step and every failure in full, ends `CHECK OK` or `CHECK FAILED: steps` |
| `tools/dev/kr <kin args>` | remote `kin` runs with host, key, Blender path and Git Bash path fixes, then parsing the JSON | Picks the first server that answers (LAN, then Tailscale) and prints status, error, log tail, results and finding counts; `--raw` for the full JSON |
| `tools/dev/ks '<cmd>'`, `ks --get <remote path> <dir>` | ssh and scp by hand | One shell command on the server, or copy files back |
| `tools/teardown/teardown.sh fetch <name> <url> <dir> [start len]` | download, captions, transcript, two sheet passes, copy back | All on the server; prints each sheet's time range so tiles map to timestamps |
| `tools/teardown/teardown.sh crops <name> <dir> t,w,h,x,y,label ...` | one ffmpeg call and copy per panel | Native-resolution crops of tool panels |
| `python tools/dev/sheet.py out.jpg [--cols n] [--width px] images...` | reading renders one at a time | One labelled contact sheet |

What stays by hand, on purpose: reading frames and renders, reviewing diffs, writing code and
skills, deciding fixes, and committing. Scripts summarise output but always print failures whole,
so a warning is never hidden.

Server settings live outside the repo in `~/.kinema/remote.env`:
`KINEMA_HOSTS` (space-separated `user@host`, tried in order), `KINEMA_BLENDER_KEY`,
`KINEMA_BLENDER_REMOTE_EXE`.
