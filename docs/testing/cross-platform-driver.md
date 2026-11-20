# Native UI Driver

`tools/verify_ui.py` runs one process-and-observation flow with a platform adapter for window
control, input, and capture.

| Platform | Status | Native tools |
| --- | --- | --- |
| Linux/X11 | Supported | `xdotool`, ImageMagick `import`, Tesseract, `DISPLAY` |
| macOS | Supported | Swift compiler, `screencapture`, Tesseract, Accessibility permission |
| Windows | Not verified with standard Python | Fixture preparation needs descriptor-relative `O_NOFOLLOW`, which is unavailable |

Preflight checks required tools before launch. Each scenario uses an isolated fixture and app
directory. The runner identifies the owned window by process and title, captures it, checks
requested OCR markers, then verifies the process and window remain alive. Cleanup stops only the
child it launched.

These observations cover selected visible states and assertions in a scenario plan. They do not
prove unasserted edits, persistence, accessibility, or visual conformance. The Python regression
suite uses test doubles and runs headlessly; CI does not start this native driver.

See [Tools](../../tools/README.md) for installation and usage.
