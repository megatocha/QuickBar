# Security

Please don't open a public issue for a vulnerability. Use [private reporting](https://github.com/megatocha/QuickBar/security/advisories/new) instead. You will get an answer within a week.

Fixes go into the latest version only: the program updates itself.

What is worth a look:

- `update.rs` of [barkit](https://github.com/megatocha/barkit/blob/main/src/update.rs) downloads an exe over HTTPS from GitHub Releases, compares its SHA-256 with the one from the GitHub API, starts it once with `--version` and puts it in place. The hash protects from a damaged file, not from a stolen GitHub account: the exe has no code signature.
- `src/keys.rs` gets every key press from Windows while Win+A or a key for the languages is turned on. It must not keep or pass on anything but these combinations.
- `src/media.rs` and `src/bluetooth.rs` show names and covers that come from other programs and devices.
- `src/settings.rs` reads a file that anybody with access to the user's profile can edit.

The program runs with the rights of the user and never asks for administrator rights.
