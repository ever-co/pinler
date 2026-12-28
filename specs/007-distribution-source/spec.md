# Download the source of a self-hosted deployment

A visitor to a Pinler deployment built with the Linux amd64 redistribution profile can download the first-party source used to build that deployment. The download works for someone who has neither a Pinler account nor access to the operator’s Git repository. This feature contributes to [distribution task T013](../001-research-roadmap/tasks.md).

## Acceptance

- The signed-out page and the signed-in workspace offer the source download. Both links refer to the same artifact on that deployment. A visitor can follow the link using a keyboard and save it on desktop or mobile.
- An operator can identify the release inputs and compare the downloaded bytes with the artifact produced by the build. The archive includes the application, extensions, migrations, package locks, license, notices and build instructions needed to rebuild the selected runtime.
- A recipient can start a fresh build from the downloaded source with access to the ordinary dependency registries. Access to the operator’s Git repository, tenant keys, databases and supplier accounts is unnecessary.
- The default hosted profile keeps its existing sign-in and deployment behavior. It does not advertise or serve the optional source bundle. Publishing the product repository remains a separate maintainer decision.
