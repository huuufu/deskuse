---
title: "\"Windows protected your PC\": running an unsigned binary"
description: DeskUse is not code-signed yet. What SmartScreen and Smart App Control show, how to verify the download first, and how to run it.
sidebar:
  label: SmartScreen warning
  order: 20
---

Windows shows "Windows protected your PC" because the DeskUse binaries are not code-signed; after you have verified the download, choose **More info** and then **Run anyway**, or unblock the files before you run them.

## Why you see this warning

Microsoft Defender SmartScreen checks downloaded programs against two signals: who signed the file, and how many people have run that exact file without problems. DeskUse has neither yet:

- `deskuse.exe` and `deskuse-tsfunnel.exe` are not code-signed. There is no date for signing.
- Microsoft says that for unsigned files, reputation "must build for each new version of your files, starting with zero reputation". So the warning can come back with every new release.

Source: Microsoft, [SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

The warning says nothing about whether the program is harmful. It says Windows does not know it.

## Verify the download first

Before you tell Windows to run it, check that the file is the one the project published:

1. Compare the zip's SHA-256 hash with the release's `SHA256SUMS` file.
2. Optionally, check the GitHub build attestation with `gh attestation verify`.

The commands are in [Install: verify the download](../start/install.md#verify-the-download). If a check fails, delete the file and do not run it.

## Run it past SmartScreen

### Option 1: Run anyway

1. Double-click `deskuse.exe`.
2. When "Windows protected your PC" appears, select **More info**.
3. Check that the app name shown is `deskuse.exe`, then select **Run anyway**.

Expect to see the warning again for each new version, because each one starts with zero reputation.

If there is no **Run anyway** button, your organization's policy may not allow it. Microsoft notes: "Enterprise policy can prevent continuation entirely." Ask your IT department.

### Option 2: Unblock the files

Windows marks files downloaded from the internet, and SmartScreen checks files that carry that mark. After you have verified the download, you can remove the mark.

- **File Explorer:** right-click the file, choose **Properties**, select **Unblock** on the **General** tab, then **OK**.
- **PowerShell:** unblock every file in the program folder at once:

  ```powershell
  Get-ChildItem C:\Tools\deskuse | Unblock-File
  ```

`Unblock-File` removes the `Zone.Identifier` mark and does the same as the **Unblock** button in Properties. Source: Microsoft, [Unblock-File](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/unblock-file).

If you only use a stdio client, the client starts `deskuse.exe` itself, and you may never see the dialog. How SmartScreen treats a program started by an AI client has not been tested. Unblocking the folder before you connect a client means you do not depend on it.

## Smart App Control

Smart App Control is a Windows 11 feature that is stricter than SmartScreen. Microsoft documents that it:

- "will block execution of unsigned files unless the file has a positive reputation";
- applies its checks "to all executable files, not just those downloaded from the Internet";
- has "no way to bypass Smart App Control protection for individual apps".

Sources: Microsoft, [SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) and [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003).

We have not tested DeskUse with Smart App Control turned on. Based on Microsoft's description, expect it to block `deskuse.exe`, and also `deskuse-tsfunnel.exe` when the server starts it for remote access. Because Microsoft says there is no per-app exception and that the checks cover every executable file, do not expect "Run anyway" or unblocking to get past it.

Your choices:

- **Use another PC or a virtual machine** where Smart App Control is off. A VM is a good place to try DeskUse anyway; see [Run it in a VM or a separate Windows account](../guides/run-in-a-vm.md).
- **Turn Smart App Control off** in the settings of the Windows Security app (Microsoft's FAQ points to its App & browser control section). This removes its protection for every program on the PC, not only this one. Read Microsoft's [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) first: it explains when the feature can and cannot be turned back on.
- **Wait for signed releases.** There is no date for them.

## Antivirus warnings

An antivirus program may flag DeskUse even if the download is genuine. The program does things that some malware also does:

- it captures the screen;
- it sends mouse and keyboard input to other programs and watches physical input (to pause when you use the mouse);
- it runs shell commands;
- it can start a tunnel that makes the PC reachable from the internet (`deskuse-tsfunnel.exe`).

If your antivirus flags a file:

1. Verify the file against `SHA256SUMS` and the attestation (see [Install: verify the download](../start/install.md#verify-the-download)).
2. If the file is genuine, report it to the antivirus vendor as a false positive. For Microsoft Defender, use the [Microsoft Security Intelligence submission portal](https://www.microsoft.com/en-us/wdsi/filesubmission).
3. Tell the project which product flagged which file and version (see [Get help and report problems](./support.md)).

Do not turn off your antivirus to run DeskUse.

## Related

- [Install DeskUse](../start/install.md)
- [Troubleshooting](./troubleshooting.md)
- [Known limitations](./known-limitations.md)
- [Security model](../concepts/security-model.md)
