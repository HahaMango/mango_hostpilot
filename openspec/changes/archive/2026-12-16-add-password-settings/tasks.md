## 1. Backend password update

- [x] 1.1 Preserve the runtime config path and make the active password hash safely updateable.
- [x] 1.2 Reuse atomic TOML password-hash writing and implement the authenticated, CSRF-protected password update endpoint with validation and session invalidation.

## 2. Settings UI

- [x] 2.1 Add the settings route and left-menu entry.
- [x] 2.2 Build the Chinese password settings form with new password, confirmation, validation, and successful re-login flow.

## 3. Verification

- [x] 3.1 Build the embedded frontend and run Rust formatting, clippy, and release build checks.
