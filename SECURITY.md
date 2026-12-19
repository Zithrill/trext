# Security

T-Rext shows documents that may come from anywhere, including ones written by an AI agent acting on untrusted input. It is built on the assumption that a document can be hostile.

## What a document cannot do

- **Reach the network.** Nothing is fetched unless the person at the keyboard allows it: in the settings file, with `--remote`, or with `R` for the document on screen. The control socket and the agent hook cannot turn fetching on, and `trext ctl open` refuses addresses.
- **Reach the local network even when fetching is allowed.** Only `https://` on the standard port is fetched. The host is resolved first and refused if any address is private, loopback, link-local or otherwise not public; the connection is then pinned to the address that was checked, and each redirect is checked again.
- **Read local files from a remote document.** A document that came from the network can name only remote images.
- **Run code.** No code block, link or directive is ever executed.
- **Inject HTML into an export.** Exported pages escape all text, drop raw HTML, allow only `http`, `https` and `mailto` links, and carry a content security policy that forbids scripts.
- **Write files.** The only edit is ticking a task, made at the reader's keypress, and refused if the file changed since it was read.

Wiki links and embedded notes are resolved only inside the folder that holds the document's `.obsidian` or `.git` folder.

## Known limits

- Downloads use the system's `curl`, and images other than PNG are converted by the system's own tools (`sips`, Quick Look, ImageMagick). A flaw in those could be reached by a hostile image once remote loading is allowed.
- The control socket is a Unix socket in a directory only the user can enter. Any program running as the same user can steer the viewer.
- Comments sent to an agent are pasted as text and never submitted, but the reader should still read what was pasted before pressing Return.

## How the repository is kept

- Only the maintainer can push. `main` cannot be force-pushed or deleted.
- CI runs with a read-only token and no secrets. It may use only GitHub's own actions, pinned to a commit, and a pull request from outside waits for approval before CI runs on it.
- The crate has no third-party dependencies, and CI fails if one appears.
- Secret scanning and push protection are on.

## Reporting a problem

Please report vulnerabilities privately through [GitHub's advisory form](https://github.com/Zithrill/trext/security/advisories/new), not in a public issue. Include a document or command that shows the problem. You should hear back within a week.
