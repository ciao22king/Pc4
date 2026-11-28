_This release was written by an AI agent (OpenHands) on behalf of the Pc4
maintainer._

## Downloads

| Platform | File |
|---|---|
| Linux x86-64 | `Pc4-__VERSION__-x86_64.AppImage` |
| Windows 10/11 x64 | `Pc4-__VERSION__-windows-x64.exe` |
| macOS 11+ (Intel and Apple silicon) | `Pc4-__VERSION__-macos-universal.dmg` |

**Linux.** `chmod +x Pc4-__VERSION__-x86_64.AppImage` then run it. Nothing to
install and no root needed; it wants X11 or Wayland for the window.

**Windows.** Run the `.exe` directly. It is one file with the C runtime linked
in, so there is nothing to install. SmartScreen warns about an unsigned binary:
More info, then Run anyway.

**macOS.** Open the image, drag Pc4 into Applications. The bundle is ad-hoc
signed, not notarised, so the first launch needs a right-click then Open, or

```sh
xattr -dr com.apple.quarantine /Applications/Pc4.app
```

The disk image holds a universal binary; the AppImage is built on Ubuntu 22.04
and needs glibc 2.35 or newer. Check the downloads against `SHA256SUMS.txt`.

## What this is

The desktop library, the loaders (homebrew ELF, SELF, a decrypted PKG or a
folder with the boot file), the HLE kernel, the interpreter, the loading-screen
preload and the settings UI all work. Add a game, press Play, watch the preload
run, read the log.

The Vulkan backend is still a stub, so no game draws frames yet on any platform.
This release is the shell the rest gets built on. No Sony firmware, BIOS or game
data is included or required, ever.
