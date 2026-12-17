# Checking a download

Every file on Vox's [GitHub releases](https://github.com/machineink/vox/releases) is signed
when it is built, so you can check that it came from this project and wasn't changed. There are
four downloads:

- **vox-client**: the desktop game. Releases tagged `v…`.
- **vox-server**: the servers, for running Vox yourself (Linux, x64 and arm64). Releases tagged
  `v…`.
- **vox-stream**: Vox Stream, the streaming app, for Windows and Linux. Releases tagged `avatar-v…`.
- **vox-launcher**: the desktop launcher, for Windows, macOS and Linux. Releases tagged `launcher-v…`.

Each release has, for each download:

- the files: a `.zip` (Windows), a `.tar.gz` (Linux and macOS), and for vox-stream a
  `-setup.exe` installer; for vox-launcher a `-setup.exe`, a `.dmg`, an AppImage and a `.deb`;
- `<name>-<version>-SHA256SUMS.txt`: the SHA-256 checksum of each of those files;
- `<name>-<version>-SHA256SUMS.txt.sigstore.json`: the signature on that list.

You only need one of the two ways below.

## With the GitHub command line

[`gh`](https://cli.github.com/) checks that a file was built by this repository's release
workflow, from its source:

```bash
gh attestation verify vox-client-v0.4.0-linux-x64.tar.gz -R machineink/vox
```

It prints `Verification succeeded!` and the workflow that built the file. The repository was
`johnbellone/vox.fail` until 2026-12-04: files released before then (`launcher-v0.1.0`, `v0.3.0`
and older) name that repository in their signatures, so check them with `-R johnbellone/vox.fail`,
and with `johnbellone/vox\.fail` in place of `machineink/vox` in the cosign check below. Anything else means
the file isn't one this project built: don't run it.

## With cosign and sha256sum

[cosign](https://docs.sigstore.dev/cosign/system_config/installation/) checks the signature on
the checksum list, and `sha256sum` checks your file against the list:

```bash
cosign verify-blob vox-client-v0.4.0-SHA256SUMS.txt \
  --bundle vox-client-v0.4.0-SHA256SUMS.txt.sigstore.json \
  --certificate-identity-regexp '^https://github\.com/machineink/vox/\.github/workflows/(steam|servers|avatar|launcher)\.yml@refs/tags/(avatar-|launcher-)?v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
sha256sum -c --ignore-missing vox-client-v0.4.0-SHA256SUMS.txt
```

The first command prints `Verified OK`. The second prints `OK` beside each file you downloaded.
On Windows, `Get-FileHash <file>` in PowerShell gives the checksum to compare by eye.

## After unpacking

Every archive unpacks to one folder holding a `MANIFEST.sha256`: the checksum of every file in
it. To check nothing has changed since (a damaged disk, a file you edited by mistake), run this
inside the folder:

```bash
sha256sum -c --quiet MANIFEST.sha256
```

It prints nothing when every file matches, and names any file that doesn't.

## Windows warnings

The Windows programs aren't signed with a Windows (Authenticode) certificate yet, so SmartScreen
may say the app is unrecognised. The checks above are what show it's genuine. Then choose
**More info** → **Run anyway**.
