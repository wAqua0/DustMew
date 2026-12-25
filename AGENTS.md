# DustMew

`wAqua0/DustMew` is public. Leave `wAqua0/Slate` available for the GitHub redirect from older update clients.

Keep the current version for routine changes. At least every 10 commits since the last version review, review the changes and commit summaries together. Choose the appropriate release version, check the package, lockfile, manifest, README, binary path and checksum, and record the version and any summary corrections in the review commit. Include the current version in new commit summaries. Correct unpublished messages before pushing and preserve published history.

Summarize each logical update in the GitHub commit history. State what was added, changed, or removed as applicable. Group related edits together and omit step-by-step activity logs.

For DustMew changes the owner asks you to implement, verify the change, review the staged diff, commit the relevant files and push to the tracked GitHub branch. Check that the remote contains the commit. Respect any request to keep a change local. Preserve unrelated edits and never force-push over remote work.

Keep local scan reports, machine inventories, screenshots of installed software, and temporary build files out of Git. Publish the verified portable executable as `release/<version>/DustMew.exe` and the identical bytes in the legacy `dist/` subfolder as `Dustmew.exe` and `Slate.exe` for old update clients. Publish the native ARM64 executable separately as `release/<version>/DustMew.arm64.exe`. Keep the existing Slate preferences, Run value and single-instance ID compatible.

For each new executable published to main, increment `BUILD` in `src/update.rs` before building. In the same commit, match `update.json` to the version, build number and verified `sha256` (x64) and `sha256_arm64` (ARM64) values, summarize the changes in two short Russian lines and refresh the README checksums.

Use disposable fixtures for cleanup tests. On the owner's PC use read-only inspection for real app checks. Do not clear real caches, change Windows startup, or close running programs during tests.
