THIRD-PARTY SOFTWARE NOTICES: Go modules in deskuse-tsfunnel.exe
================================================================

deskuse-tsfunnel.exe is built from sidecars/tsfunnel in this repository
(MIT License, see LICENSE) and statically links the Go modules listed below,
including Tailscale (tailscale.com, BSD-3-Clause). It also contains the Go
standard library and runtime; their license is reproduced at the end of this
file.
{{ range . }}
--------------------------------------------------------------------------------
{{ .Name }} {{ .Version }}
License: {{ .LicenseName }}
License URL: {{ .LicenseURL }}

{{ .LicenseText }}
{{ end }}
