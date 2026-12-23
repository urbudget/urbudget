# Security

Please report security problems privately, not in a public issue: email
**support@urbudget.app** with "Security" in the subject, or use GitHub's private vulnerability
reporting on this repository. Say what you found, how to reproduce it, and what it lets someone do.
You'll get a reply within a few days.

This covers the apps in this repository and the service at urbudget.app: accounts, sign-in, the
sync subscription and encrypted sync storage. The apps encrypt budget contents on your devices before upload.
The service stores encrypted checkpoints and updates along with operational metadata such as
account and budget IDs, membership, versions and object sizes. See the
[sync protocol](web/SYNC_V2.md) for recovery, device approval and access changes.

Please don't test against other people's accounts or data, or run load tests against urbudget.app.
A local server for testing is described in [web/README.md](web/README.md).
