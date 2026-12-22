# The HybridSlicer website

The source of [hybridslicer.de](https://hybridslicer.de): plain static pages in English and German,
made by a small Python script. No PHP, no database, no Node server.

    python3 website/build.py          # writes website/dist/ (not committed)

It needs Python 3. With [Pillow](https://pypi.org/project/pillow/) the pictures become small WebP
files and the icons and the share picture are made in their sizes; without it the PNG files are
copied as they are.

## Where the content comes from

The wording of the pages is in `pages.py`, but what they show of the program comes from the
repository, so the site follows each release. Rebuild after any of these change:

| On the site | From |
| --- | --- |
| Wiki (`/wiki/`) | `docs/manual.md` and its pictures in `docs/manual/images/` |
| Changelog (`/changelog/`) | every `release-notes/vX.Y.Z.md`, newest first, dated by its git tag |
| Download links and the version | the version in `Cargo.toml`, and the file names `release.yml` gives the installers |
| Every feature, the apt, Flatpak and checksum commands | the `## Features` and `## Download` sections of `README.md` |
| Screenshots on the start page | `docs/*.png` and `docs/manual/images/`; the German pages use the pictures in `docs/de/` instead, with the program in German (all made by `docs/make-pictures.sh`) |
| Icons and the share picture | `assets/icon-256.png`, `assets/icon-512.png` |
| The starter bears on the start page's plate | `website/src/bear.bin`, the program's starter bear made coarser; remake it with `cargo test website_bear -- --ignored` when the bear changes |

`build.py` reads the README by its structure: each `<details>` block under `## Features` becomes
an entry of the feature list, and the commands under `## Download` are found by what they run
(`apt install`, `flatpak install`, `gpg --verify`). The build stops with a message if one goes
missing. In the browser, `site.js` asks GitHub for the newest release and points the download
buttons at its files, so they stay right even before the site is rebuilt.

Build the site after the release is published: before that, the new version's files don't
exist yet.

| File | What |
| --- | --- |
| `build.py` | Reads the repository, renders Markdown, makes the pictures, writes every page |
| `pages.py` | The pages and their wording, each in English and German |
| `src/site.css`, `src/site.js` | Look and behaviour (theme, language, the 3D plate on the start page drawn with WebGL, the wiki's search) |
| `src/fonts/` | IBM Plex Sans, IBM Plex Mono and Archivo, under the SIL Open Font License (`OFL.txt`) |
| `src/htaccess` | Server settings, copied to `dist/.htaccess` |

## Putting it online (Hostinger)

The workflow `.github/workflows/website.yml` builds the site and copies it to Hostinger over SSH
with rsync: whenever the site's sources change on `main`, after each release's installers are
attached, and by hand (Actions › Website › Run workflow). It always links the newest published
release on GitHub, so release notes merged before their release stay off the site until it's out.
Each run keeps the built site as an artifact.

Hostinger's firewall sometimes doesn't answer a GitHub runner at all: the upload then fails with
`Connection timed out` on port 65002, while the same port answers from home. So the upload
(`website/upload-ci.sh`) runs in up to three jobs, each on a fresh runner with another address:
at once, after 2 minutes and after 10 more. A try that fails names its runner's address in a
warning; if every try fails, give those addresses to Hostinger's support, or upload from your own
computer with `website/deploy.sh` (below).

One-time setup:

1. In hPanel open **Erweitert › SSH-Zugang** and turn SSH on. Note the address, port (65002) and
   user.
2. Make a key just for this, without a passphrase: `ssh-keygen -t ed25519 -N "" -f hostinger-deploy`.
   Add `hostinger-deploy.pub` under **SSH-Schlüssel** in the same place.
3. Find the folder of the site: `ssh -p 65002 user@address ls domains/hybridslicer.de` should list
   `public_html`. If it is somewhere else, set `HOSTINGER_PATH` below.
4. In GitHub, under **Settings › Secrets and variables › Actions**, add:
   - secrets `HOSTINGER_SSH_KEY` (the content of `hostinger-deploy`) and `HOSTINGER_KNOWN_HOSTS`
     (the output of `ssh-keyscan -p 65002 address`);
   - variables `HOSTINGER_SSH_HOST` and `HOSTINGER_SSH_USER`, and if they differ from the
     defaults, `HOSTINGER_SSH_PORT` (65002) and `HOSTINGER_PATH`
     (`domains/hybridslicer.de/public_html`).
5. Run the workflow once by hand and check the site.

From your own computer, `website/deploy.sh` does the same: it builds, then sends `dist/` with the
same variables set in your shell (and your own SSH key). `website/deploy.sh --dry-run` lists what
would change without changing anything. Files on the server that the build no longer makes are
deleted, so keep nothing else in that folder (Hostinger's `.well-known/` stays).

By hand, without SSH: zip the **contents** of `dist/` (with the hidden `.htaccess`), upload the zip
in hPanel's File Manager into `public_html`, and *Extract* it there.

The free SSL certificate covers hybridslicer.de and www, and `.htaccess` sends every visitor to
`https://hybridslicer.de`. If HTTPS fails although hPanel shows the certificate as active, turn the
CDN (Leistung › CDN) off and on again: it then picks the certificate up.
