## Agent skills

### Issue tracker

Track issues and specs in GitHub Issues for `nollidnosnhoj/winwideman`. See `docs/agents/issue-tracker.md`.

### Triage labels

Use the five default triage labels in `docs/agents/triage-labels.md`.

### Domain docs

WinWideMan uses a single-context layout with `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.

## Windows development

- For build and test commands, see [README.md → Development](README.md#development). Use the private desktop test for Win32 behavior. It shares the running manager’s single-instance lock.
- Test layout and workspace changes in `src/tests.rs`. Keep geometry in `src/layout.rs` and window state transitions in `src/manager.rs`.
- When changing settings or actions, update the embedded defaults in `config.toml`, the parser in `src/config.rs` and the relevant CLI help and README examples. Verify a fresh `init` with a temporary `APPDATA` directory so existing user settings stay intact.
- For tray changes, exercise both sent and posted notifications. Explorer can call the window procedure directly, bypassing the message loop.
