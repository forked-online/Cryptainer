# Decisions

Newest first. The reasons are in the plan's section 8.

- 2026-12-28: Android jobs talk to the system through `Background.kt` and JNI, not Tauri plugin calls, which need a window.
- 2026-12-28: Release builds for Android have no internet permission.
- 2026-12-28: Owner: implement everything, with the recommended choices ([plan, section 8](plans/v2-rewrite-plan.md)).
- 2026-12-28: Owner: Native design, full feature parity.
