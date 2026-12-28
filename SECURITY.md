# Security and privacy reporting

For a vulnerability, use GitHub private vulnerability reporting if the repository owner enables it. If no private reporting channel is configured, ask the maintainer for one without posting exploit details, credentials or private captures publicly. No private contact address has been invented for this source snapshot.

Logs may contain app/window titles, usernames and filesystem paths. Redact them before sharing. Do not upload config.toml, local profiles, recordings, signing keys, tokens or crash dumps containing private data to issues.

Capture scope is selected explicitly. A chosen window/program must not silently become desktop capture. Source discovery is local to the current machine. There is no application telemetry or online updater in this release. An app being selected is not a guarantee against content inside that app changing.

Release binaries are currently unsigned. Never disable antivirus or add exclusions to run a build. Report a detection name/vendor/version privately where appropriate; a hash or signature alone does not establish malware clearance.

Before publishing or adding dependencies: review ownership/licenses, dependency changes, release contents and high-confidence secret matches. The export script is a guardrail, not an exhaustive secret scanner or legal/security certification.
