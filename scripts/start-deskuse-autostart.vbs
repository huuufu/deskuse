Set fso = CreateObject("Scripting.FileSystemObject")
dir = fso.GetParentFolderName(WScript.ScriptFullName)
exe = dir & "\deskuse.exe"
If Not fso.FileExists(exe) Then
    exe = dir & "\..\target\release\deskuse.exe"
End If
' Arguments given to this script are passed on in front of the subcommand. The start-at-login
' setting uses this for --config "<path>", so an instance that runs with its own config file
' starts with that file again at sign-in.
extra = ""
For Each arg In WScript.Arguments
    extra = extra & " """ & arg & """"
Next
Set sh = CreateObject("WScript.Shell")
sh.CurrentDirectory = dir
sh.Run """" & exe & """" & extra & " serve --silent", 0, False
