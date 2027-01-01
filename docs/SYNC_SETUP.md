# Multi-Device Sync & Backup Setup (`v1.1.0+`)

Kagami (`kagami-sync`) is Kotozumi’s multi-device sync engine. It uses a **local-first, offline-first** synchronization architecture. All data lives locally in SQLite (`kotozumi.db` in WAL mode), and every sync operation runs a pure deterministic merge engine (`src-tauri/src/sync/merge.rs`) before writing back to the remote target.

---

## 1. Portable vs. Device-Local Data

Kotozumi strictly separates portable profile data from device-specific configuration:

| Synced (Portable — `PortableProfileSnapshot`) | Strictly Local (NEVER Synced or Exported) |
| --- | --- |
| Stable `deviceId` (UUID) for session attribution | Local game executable paths (`exe_path`) |
| Visual Novel library metadata (`vndb_id` / `jiten_deck_id` / `vn_uuid`), title, reading status, Jiten metrics, remote cover URL, notes, `updated_at`, `deleted_at` tombstone | `WINEPREFIX`, Wine/Proton/umu-run runner paths, per-game and global launch arguments |
| Reading sessions (`session_uuid`, `vn_key`, `device_id`, timestamps, `chars_read`, `active_seconds`, `lines_read`) | Cached cover art files on local disk (`covers/`) |
| Known vocabulary (`known_words`: lemma, reading, state, source, `updated_at`, `deleted_at` tombstone) | Capture window selection, PipeWire/WASAPI audio device settings |
| Portable preferences (UI language, theme, Reader typography, `afkTimeoutSecs`, WebSocket preset/URL, `autoOpenReader`, daily goal) | Offline dictionary `.zip` / `.csv` files and `dict_*` tables |
| — | Credentials (`X-Api-Key` for Jiten, GitHub OAuth `access_token`) — stored **exclusively** in the OS keyring (`Secret Service`, Windows Credential Manager, or macOS Keychain) |

When a synced visual novel arrives on a new machine where it has no local executable path yet, Kotozumi displays all of its reading stats intact along with a **Link local executable** button on its card.

---

## 2. Deterministic Merge Rules

- **Reading sessions:** Set union by immutable `session_id` (UUID). Reading offline on Linux and Windows simultaneously preserves both sessions cleanly.
- **Known words:** Set union by `(lemma, reading)`. Conflicts between updates and deletions resolve via Last-Write-Wins (LWW) using UTC ISO-8601 timestamps and `deleted_at` tombstones.
- **Visual novels & portable preferences:** LWW by UTC ISO-8601 timestamp with tombstones for deleted VNs. Local device bindings (`exe_path`, `wine_prefix`, `launch_args`, `cover_local_path`) are always preserved.

---

## 3. Cloud Sync: GitHub OAuth Device Flow + Private Gist

Kotozumi's built-in cloud sync requires **no external backend server or hosted database**. It authenticates with GitHub using RFC 8628 **Device Flow** (`scope=gist`) and stores `kotozumi-sync.json` inside a single **private Gist** owned by your GitHub account, using `ETag` / optimistic concurrency checks to prevent lost updates.

### Enabling Cloud Sync in Custom Builds (`KOTOZUMI_GITHUB_CLIENT_ID`)

1. Open [GitHub Developer Settings → OAuth Apps](https://github.com/settings/developers) and create a new **OAuth App**.
   - **Application name:** `Kotozumi` (or your fork's name)
   - **Homepage URL:** `https://github.com/Weirdtions/kotozumi`
   - **Authorization callback URL:** `http://127.0.0.1` (unused by Device Flow, required by GitHub's form)
2. In the OAuth App's settings page, check **Enable Device Flow** and save.
3. Copy the **Client ID** (no Client Secret is needed or used by Device Flow).
4. Pass the Client ID at compile time when building Kotozumi:

```bash
export KOTOZUMI_GITHUB_CLIENT_ID="Ov23liYourClientIdHere"
pnpm tauri build
```

For release builds, create the repository variable `KOTOZUMI_GITHUB_CLIENT_ID` under **Settings → Secrets and variables → Actions → Variables**. The [release workflow](../.github/workflows/release.yml) passes this public ID to the Linux and Windows builds. Never put a client secret here. Changing the variable only affects future builds.

### Behavior When `KOTOZUMI_GITHUB_CLIENT_ID` Is Absent

If a binary is compiled without `KOTOZUMI_GITHUB_CLIENT_ID`, the rest of the application continues to work normally:
- **Settings → Account, Sync & Backups** displays a clear notice explaining that built-in cloud sign-in is disabled for that build.
- Users can either paste their own GitHub OAuth App Client ID into the optional override field, use **Local Sync Folder**, or use portable `.kotozumi.json` backups.

---

## 4. Local Sync Folder (`FolderSyncProvider`)

For users who prefer self-hosted or third-party file synchronization (**Syncthing**, **Nextcloud**, **Google Drive**, **OneDrive**, **Dropbox**):

1. Open **Settings → Account, Sync & Backups → Synced Folder**.
2. Click **Choose folder** and pick any folder synced across your machines.
3. Click **Sync now** (and optionally enable **Automatic synchronization** on startup and session end).

Kotozumi reads `kotozumi-sync.json`, runs the deterministic merge engine, and writes updates atomically via a temporary file (`sync_all` + `rename`) with content-hash optimistic concurrency checks so partial writes never corrupt synced state.

---

## 5. Upgrade Safety Backups & Portable `.kotozumi.json` Files

- **Automatic Pre-Migration Backups:** Whenever a newer Kotozumi version detects pending SQLite migrations on startup, it creates a WAL-safe standalone backup in `<app_data>/backups/kotozumi-pre-v<version>-<timestamp>.db` via SQLite `VACUUM INTO` before running migrations (automatically rotating to keep the 5 most recent backups).
- **Manual Export / Import:** In **Settings → Account, Sync & Backups**, you can export a portable `.kotozumi.json` file (with `schemaVersion` and structural validation). Importing supports:
  - **Merge (non-destructive, recommended):** merges the backup into your current profile.
  - **Replace:** replaces portable library/sessions/vocabulary with the backup contents while preserving matching local executable bindings.
  - Both modes automatically create a `kotozumi-pre-import-<timestamp>.db` safety backup before touching the database, and reject corrupt or unsupported files without mutating local data.
