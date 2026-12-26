# RustMew

`wAqua0/RustMew` is public. Leave `wAqua0/Slate` and `wAqua0/DustMew` available for GitHub redirects from older update clients.

Keep the current version for routine changes. At least every 10 commits since the last version review, review the changes and commit summaries together. Choose the appropriate release version, check the package, lockfile, manifest, README, binary path and checksum, and record the version and any summary corrections in the review commit. Include the current version in new commit summaries. Correct unpublished messages before pushing and preserve published history.

Summarize each logical update in the GitHub commit history. State what was added, changed, or removed as applicable. Group related edits together and omit step-by-step activity logs.

For RustMew changes the owner asks you to implement, verify the change, review the staged diff, commit the relevant files and push to the tracked GitHub branch. Check that the remote contains the commit. Respect any request to keep a change local. Preserve unrelated edits and never force-push over remote work.

Keep local scan reports, machine inventories, screenshots of installed software, and temporary build files out of Git. Publish the verified portable executables as `release/<version>/RustMew.exe` and `release/<version>/RustMew.arm64.exe`. For older updaters keep identical copies under the same directory as `DustMew.exe` and `DustMew.arm64.exe`, plus `dist/Dustmew.exe` and `dist/Slate.exe` for legacy x64 clients. Keep the existing Slate preferences, Run value and single-instance ID compatible.

For each new executable published to main, increment `BUILD` in `src/update.rs` before building. In the same commit, match `update.json` to the version, build number and verified `sha256` (x64) and `sha256_arm64` (ARM64) values, summarize the changes in two short Russian lines and refresh the README download links.

Use disposable fixtures for cleanup tests. On the owner's PC use read-only inspection for real app checks. Do not clear real caches, change Windows startup, or close running programs during tests.
