# Build Cat.1 firmware with an AI assistant

The [Nuwa build skill](../SKILL.md) works independently of this guide. It covers installation, project creation, compilation, offline checks, and authorized USB flashing. It ships in the repository root and in every platform archive.

## Use it once

Open your application directory in an AI coding assistant that can run terminal commands. Give the assistant the path to `SKILL.md` or attach the file. Include the location of the extracted Nuwa CLI if it is outside PATH. For example, use one of the following requests.

> Read the attached SKILL.md. Check my existing Nuwa and Zig installations, set up the missing tools, and register the SDK from main. Create StarBadge for the NT26F8D0 round display. Build it, validate the application package offline, and give me its path and SHA-256. Leave USB untouched.

> Follow SKILL.md and build the existing project in this directory. Preserve its modem and base package. If the build fails, diagnose the first error and tell me what changed.

## Install for repeated use in Codex

Copy `SKILL.md` into `.agents/skills/nuwa-build/` in your application repository. To make it available across projects instead, use `~/.agents/skills/nuwa-build/`. These commands install the user-level copy from the extracted archive or Nuwa repository. Check for an existing customized copy before updating it.

**macOS and Linux**

```sh
mkdir -p "$HOME/.agents/skills/nuwa-build"
cp -i SKILL.md "$HOME/.agents/skills/nuwa-build/SKILL.md"
```

**Windows PowerShell**

```powershell
$skill = Join-Path $HOME '.agents\skills\nuwa-build'
New-Item -ItemType Directory -Force -Path $skill | Out-Null
Copy-Item .\SKILL.md -Destination $skill -Confirm
```

Start a new session if the skill is missing. Invoke it by name, for example `$nuwa-build build this project and verify the package offline`. If you copied the skill separately from the binaries, point the assistant at the extracted CLI or add its directory to PATH.

## Review the result before flashing

Check the modem, base package, absolute application package path, byte count, and SHA-256. A standard 1698W application has four images. The three-image `*_base.binpkg` is unsuitable for an APP0 update. Save the previous application package before a full rebuild if you need a rollback copy.

If you want to update a physical badge, provide a separate instruction or authorize both steps in your initial request.

> Use $nuwa-build to verify this application package and flash it to the one connected F8D_A badge. Check the AT model first. I authorize replacing APP0 and restarting this device. Verify the full readback and AT reconnect, then stop.

A local assistant needs USB access to perform this step. GitHub Actions builds the Nuwa executables on hosted machines. It has no access to your badge. See [USB flashing and recovery](mac-usb.md) for interrupted updates.
