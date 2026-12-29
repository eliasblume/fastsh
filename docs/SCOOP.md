# Scoop releases

After the first release, the default branch of this repository doubles as a Scoop bucket.

```powershell
scoop bucket add fastsh-fork https://github.com/eliasblume/fastsh
scoop install fastsh-fork/fastsh
```

If another bucket already supplies `fastsh`, stop its MCP servers before switching packages. Uninstall the old package with `scoop uninstall fastsh` before the install command above. Restart MCP clients after installation. Keep user preferences outside the installation directory.

Use `scoop update fastsh` for later releases. The package keeps the architecture-specific executable names and exposes the same `fastsh` command on both platforms. The standalone `fastsh update` command checks upstream releases.

## Publishing

Run **Actions → Release → Run workflow** on `main`. Enable Actions on the fork first if necessary.

- `dry-run` builds and verifies the current version and uploads a preview bundle. It makes no release, tag or commit.
- `patch`, `minor` and `major` update the package and lockfile before the Windows builds. Use `current` only if the version is already prepared and its tag is free.
- Pushing a matching `vX.Y.Z` tag at the tip of `main` also triggers publication.

The workflow tests the two native binaries, checks their SHA-256 sums, then publishes them with the manifest and license list using the job's GitHub token. The publish job stops if the tested commit is no longer the tip of `main`. It commits `bucket/fastsh.json` only after the release is public. If that final push is rejected, verify the release assets and commit the published manifest to the updated branch before releasing another version.
