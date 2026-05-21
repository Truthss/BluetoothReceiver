# Windows Packaging Constraint Evidence

Date: 2026-05-21
Topic: Packaging, package identity, and portable deployment constraints

## Source 1

- Title: Packaging overview
- URL: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/packaging/
- Why it matters: Establishes what Windows features depend on package identity and how unpackaged apps differ.

Key facts captured:

- Packaging affects which Windows integration features are available.
- Features that require package identity only work in apps that are either fully packaged (MSIX) or packaged with external location.
- Unpackaged apps do not have package identity.
- Unpackaged apps are compatible with traditional deployment styles such as `.exe`, `.msi`, custom installer, or xcopy distribution.
- Microsoft warns that if an unpackaged app hits `E_ILLEGAL_METHOD_CALL` or `APPMODEL_ERROR_NO_PACKAGE` when calling Windows APIs, the issue is missing package identity.

## Source 2

- Title: Grant package identity by packaging with external location
- URL: https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps-overview
- Why it matters: Defines the lowest-friction way to gain package identity without full MSIX installation.

Key facts captured:

- Starting with Windows 10 version 2004, an app can gain package identity by registering a package with external location.
- This still registers an identity package with the system.
- It is positioned as a lighter-weight option than full MSIX, but it is not equivalent to a pure portable executable.

## Working interpretation

- A strict "green / no-install" requirement maps best to an unpackaged desktop app or xcopy-style delivery.
- That delivery model removes package identity from the design space.
- If any required Bluetooth audio capability turns out to need package identity in practice, the project would face a hard product decision:
  - relax the portable-only rule
  - reduce scope
  - abandon the unsupported capability
