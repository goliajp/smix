# smix-target

Which device a smix command means, and how to reach its runner.

A command names a device by alias, device name, UDID or adb serial. This
crate answers, against one look at the host — the device registry, the
device ledger, simctl's device list and adb's — what that device is, whether
smix may address it, which platform drives it, and which port its runner is
on and why. Each source is read at most once per `Host`, and only when an
answer needs it.

Every smix front end (the CLI, the MCP server, flow runs) resolves devices
through it, so a device means the same thing whichever one you use.
