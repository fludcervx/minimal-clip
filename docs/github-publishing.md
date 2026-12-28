# Preparing your GitHub repository

The GitHub source ZIP from Export-OpenSource.ps1 is a clean snapshot with no .git directory or private developer commit history. It retains Bufferless/Glint credits and license notices. Local development history is preserved separately.

1. Create an empty repository in your Fludworks GitHub account/organization. Leave auto-generated README/license/gitignore off because this snapshot already contains them.
2. Extract Minimal Clip GitHub source.zip. Open the inner minimal-clip folder.
3. Initialize a fresh Git repository there, commit with your chosen public Git identity (GitHub's no-reply email can keep your personal email private), and add your new repository as origin.
4. Push that fresh history. Do not push the private development repository's existing history or point it at the new origin without a separate history review.
5. Enable private vulnerability reporting, choose repository visibility, review Actions settings and add a description. No hosting, account creation or push is performed by the export script.
6. Run the Windows build workflow. Release ZIPs contain the EXE, README, validation and license notices only. Upload signed/trusted artifacts if/when signing is configured; internet auto-updates are not yet implemented.

The maintainer repository URL and intended public Git identity are the only missing inputs for an assisted first push. Never provide passwords, private signing keys or access tokens in chat/source. Authenticate through the normal local GitHub flow.

The original Bufferless remote is kept as upstream, with push disabled, for attribution and future upstream review. The public snapshot has no remote configuration. A domain, Cloudflare account, signing purchase or payment integration is not required just to publish MIT source.
