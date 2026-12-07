Set fso = CreateObject("Scripting.FileSystemObject")
dir = fso.GetParentFolderName(WScript.ScriptFullName)
exe = dir & "\deskuse.exe"
If Not fso.FileExists(exe) Then
    exe = dir & "\..\target\release\deskuse.exe"
End If
Set sh = CreateObject("WScript.Shell")
sh.CurrentDirectory = dir
sh.Run """" & exe & """ serve --open-ui", 0, False
