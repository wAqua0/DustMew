# Slate

Keep `woqua-bublik/Slate` private unless the owner explicitly requests a visibility change.

Summarize each logical update in the GitHub commit history. State what was added, changed, or removed as applicable. Group related edits together and omit step-by-step activity logs.

For Slate changes the owner asks you to implement, verify the change, review the staged diff, commit the relevant files and push to the tracked GitHub branch. Check that the remote contains the commit. Respect any request to keep a change local. Preserve unrelated edits and never force-push over remote work.

Keep local scan reports, machine inventories, screenshots of installed software, and temporary build files out of Git. For a release, include only the verified portable executable under `release/<version>/dist/Slate.exe`.

Use disposable fixtures for cleanup tests. On the owner's PC use read-only inspection for real app checks. Do not clear real caches, change Windows startup, or close running programs during tests.
