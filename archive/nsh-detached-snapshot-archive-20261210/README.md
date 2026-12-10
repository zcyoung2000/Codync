# NSH Detached Snapshot Archive

This branch preserves file-level source, test, and documentation state from 54 detached NSH snapshots without creating branches for those snapshots or changing their worktrees. It contains 208 content-addressed files absent at the same repository paths from the 26 current NSH branch tips. File content is stored once by Git blob SHA-1; `manifest.json` maps each snapshot's relative paths and file status to either an archived object or an identical path on a remote branch.

All snapshots share base commit `e8d854a557babc74d00760ddf9f336c1b9678c96`. To reconstruct one overlay, check out that base, then restore each manifest entry's content to its listed path and apply its recorded mode. `origin-path/...` entries resolve from one of the listed remote refs; `files/...` entries are stored in this branch.

Generated applications, ZIPs, compiler outputs, test/build logs, binary artifacts, and nested `.git` metadata are not included. The original worktrees and their logs remain untouched.
