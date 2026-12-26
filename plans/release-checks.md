# Release checks: what Wiki checks by hand

Run these on the release build. The same list goes into the release notes.

- A long job shows in Croft's status bar with progress, and its Cancel stops it and leaves no files.
- A large ZIP (2 GB, or tens of thousands of files) opens in under a second and its list scrolls smoothly (AC-1).
- The archive tab follows the field's colors, in light and dark.
- Open a locked ZIP, 7z and RAR in Croft with Remember password ticked: the next open does not ask, the password shows in Keychain Access under Croft, and Forget password removes it.
- Click a picture and a text file inside an archive in Croft: both preview, and nothing new appears in the project (AC-1).
- Open a file from inside an archive (double-click or Open): it opens in Tend or Bloom; after closing the tab, `.bale-temp/` no longer holds it.
- Home, Compress…: add a folder, set a password on a ZIP and on a 7z, Create; the archive appears and opens in another tool (7-Zip or macOS Archive Utility for ZIP).
- Extract all twice: the second time asks about each file; Skip, Keep both, Replace and Apply to all do what they say.
- Choosing TAR in New archive turns the password box off and says why.
- In Croft's file tree, open a `.zip`, `.7z`, `.rar` and `.tar.gz`: each opens in a Bale tab. Also Open With and dropping one on the window.
- The Bale menu and ⌘N, ⌘O, ⌘E, ⌘⇧E do what they say while Bale is in front.
- The Modified column of a ZIP made by Finder or Explorer shows the same time as the file had.
- Leave Bale open on an archive for six minutes, then open a folder in it: it still lists. A locked one does too, without asking again.
- Install the `.sprout` for your system in Croft: it warns that the file is unsigned, installs, and Bale opens. (Not tried in a real Croft yet.)
- Windows and Linux: the package installs and opens an archive. CI builds them and starts the sidecar, no more.
- A RAR made by WinRAR, a split one included, opens and extracts.
