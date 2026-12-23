# Releasing Spectra Launcher

The version number decides everything. There is one branch, `main`, and one workflow, [`release.yml`](.github/workflows/release.yml).

| | Stable | Ultraviolet (beta) |
|---|---|---|
| Version | `1.4.0` | `1.4.0-1`, then `1.4.0-2`, `1.4.0-3`… |
| Who gets it | Everyone, Ultraviolet users included | Only people who picked Ultraviolet in Settings → Launcher → Update channel |
| On GitHub | Marked **Latest** | Marked **Pre-release** |

The order is `1.3.4` → `1.4.0-1` → `1.4.0-2` → `1.4.0`. A beta carries the number of the version it leads to, so after `1.3.4` the first beta is `1.3.5-1` or `1.4.0-1`, never `1.3.4-1`.

Use a plain number after the dash. `1.4.0-beta.1` is refused, because the Windows `.msi` cannot hold it.

## Making a release

The steps are the same for both kinds.

1. Set the version in three files:
   - `src-tauri/tauri.conf.json`: the one the workflow reads
   - `src-tauri/Cargo.toml`
   - `src-tauri/Cargo.lock`, under `name = "app"`. `cargo check` in `src-tauri` updates it for you.
2. Add a section at the top of `release.txt`, written for players. The heading must match the version exactly:

   ```markdown
   ## Changes (v1.4.0-1)

   ### ✨ Features & Improvements
   - **Name of the feature**: What it does for the player.

   ### 🐛 Bug Fixes
   - **What was wrong**: How it behaves now.
   ```

   This text goes to the GitHub release and to Settings → Changelog. For the stable version, write one section that covers everything since the last stable: most players never saw the beta notes.
3. Commit as `update 1.4.0-1` and push `main`.

**Pushing publishes.** There is no further confirmation. To push without releasing, leave the version alone: a version that already has a tag is skipped. While a release is still building it has no tag yet, so wait for it to finish before pushing again, or put `[skip ci]` in the last commit message.

## What happens after the push

1. The workflow reads the version and stops if the tag `v<version>` exists.
2. It builds Windows, macOS (Apple Silicon and Intel) and Linux into a **draft** release that nobody can see. This usually takes 10 to 30 minutes.
3. When all four builds succeed, the draft is published.
4. `latest.json` is copied to the `ultraviolet` release, unless that channel already offers something newer.

Launchers check for updates when they start:

- **Stable** reads `latest.json` from the release marked Latest. GitHub never marks a pre-release as Latest, so betas stay out.
- **Ultraviolet** reads `latest.json` from the release tagged `ultraviolet`, and falls back to the stable one if it cannot.

The `ultraviolet` release is only a holder for that file. The workflow creates it by itself. **Do not delete it, rename it or mark it as Latest.**

Someone who goes back from Ultraviolet to Stable keeps their beta until a newer stable version is out. The launcher never installs an older version.

## When something goes wrong

**A build failed.** Nothing was published. If it was a network problem, open the run in the Actions tab and choose **Re-run failed jobs**. If the code needs a fix, delete the draft release, push the fix with the same version, and it builds again.

**A published version is broken.** Fix it and release the next number: `1.4.0-2` after `1.4.0-1`, `1.4.1` after `1.4.0`. Never reuse a number: launchers that already have it will not see the change.

**Stable needs a fix while `main` already holds beta work.** The easiest way is to finish the beta and release it as stable. If that cannot wait, build the fix from the last stable version:

1. `git switch -c fix-1.3.5 v1.3.4`, then make the fix, set the version to `1.3.5` and add its notes.
2. Push the branch. In Actions → Release → **Run workflow**, pick that branch.
3. Bring the fix and its notes to `main`, then delete the branch.

Ultraviolet users on `1.4.0-2` do not get `1.3.5`, because it is older. They need a new beta with the same fix.

This path has not been used yet. The build may also be refused if the `BUILD` environment in the repository settings only allows `main`.

## Good to know

- Updates are signed with the `TAURI_SIGNING_PRIVATE_KEY` secret. If that key is lost, launchers already installed can never update again, so keep a backup outside GitHub.
- Betas use the same instances, accounts and settings as stable. A change to how they are saved must still open in the last stable version, or people will not be able to go back.
- `1.3.4` is the first version with the Ultraviolet option. Nobody on an older one can get a beta.
