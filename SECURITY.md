# Security Policy

## Scope

`ropix-assets` parses external 3D model and image files (glTF, GLB, PNG, JPEG) that may originate from untrusted sources. Memory safety, bounded resource consumption, and strict filesystem containment are core priorities.

## Reporting a vulnerability

Please do not report security vulnerabilities through public GitHub issues.

Use GitHub's **Private Vulnerability Reporting** on the [Ropix-Engine/ropix-assets](https://github.com/Ropix-Engine/ropix-assets/security/advisories/new) repository.

Include as much of the following as possible:

- Affected version or commit hash.
- Minimal reproducing input (e.g., malformed GLB/glTF/image bytes) or test case.
- Observed impact (panic, excessive memory allocation, path escape, etc.).
- Suggested mitigation, if any.

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x | Yes |
