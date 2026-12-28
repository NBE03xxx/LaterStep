# Known issues and precautions

[日本語](known-issues.md) · [Installation and removal](gdm.en.md)

These notes cover Ubuntu 26.04 (amd64) with GDM.

## Troubleshooting

| Symptom | What to do |
|---|---|
| LaterStep is missing from the login screen after installation | Select your account and check the gear menu. If it is missing, run `laterstep-check` in Ubuntu. If required checks pass, save your work and reboot. |
| Some virtual machines (including q35 configurations) lose video after resume | Do not type your password until you see the lock screen. Avoid suspend on affected VMs. Save your work and shut down instead. |
| The screen may blank during Firefox playback | Results vary with the audio track and idle inhibition method. If needed, temporarily adjust the display timeout in power settings and restore it afterwards. |

## Before you start

- Full-screen sharing continues across workspaces. Stop sharing before opening private content.
- Physical external monitors and touchpads still need testing. Firefox GPU video decoding has only been verified in a test configuration.
- Include steps and setup in [bug reports](https://github.com/NBE03xxx/LaterStep/issues/new/choose). [Report vulnerabilities privately](https://github.com/NBE03xxx/LaterStep/security/advisories/new).
