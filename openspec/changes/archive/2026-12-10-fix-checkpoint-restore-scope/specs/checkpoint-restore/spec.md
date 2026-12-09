## REMOVED Requirements

### Requirement: Restore resets work tree and index
**Reason**: In a subdirectory workspace the whole-repository `read-tree --reset -u` deleted tracked files outside the workspace (R-2), and the trailing `git reset --quiet HEAD` unstaged the user's staged changes on every rewind/undo (R-11).
**Migration**: Replaced by "Restore is confined to the workspace prefix" and "Restore preserves the user's index". Callers keep the same functions and signatures.

## ADDED Requirements

### Requirement: Restore is confined to the workspace prefix

The system SHALL restore a checkpoint by changing only paths under the workspace's prefix inside the repository, leaving every path outside it unchanged in content and existence.

#### Scenario: Subdirectory workspace keeps outside files

- **GIVEN** a repository with tracked `sub/a.txt` and `other/b.txt`, an uncommitted edit in `other/b.txt`, and the workspace `sub/`
- **WHEN** the agent runs `fs_write` on `sub/a.txt` and the user runs `/rewind` to before it
- **THEN** `sub/a.txt` has its previous content and `other/b.txt` exists with the uncommitted edit intact

#### Scenario: Root workspace behaves as before

- **GIVEN** the workspace is the repository root
- **WHEN** the user rewinds to before an `fs_write`
- **THEN** the work tree under the root matches the checkpoint tree

### Requirement: Restore preserves the user's index

The system SHALL leave the repository's real index unchanged by a checkpoint, a rewind and an undo.

#### Scenario: Staged change survives a rewind

- **GIVEN** the user staged `notes.md` with `git add` and the agent then ran `fs_write` on `a.txt`
- **WHEN** the user runs `/rewind` to before the write, and later `/undo`
- **THEN** `git diff --cached --name-only` still lists `notes.md` after each command
