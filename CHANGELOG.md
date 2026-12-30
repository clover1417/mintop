# Changelog

## 0.1.0

First release.

- See which app is using your GPU memory (or anything else). Open it to find the exact process.
- Every GPU gets its own history and its own list of programs. NVIDIA, AMD, intel, jetson and apple silicon.
- Sort by any column, filter by name or PID, freeze the screen, use the mouse.
- Ask an app to exit, or force it. mintop checks it is still the same process before touching it.
- `mintop --once` prints one plain report for scripts and bug reports.
- Smooth charts in kitty, block charts everywhere else. `NO_COLOR` works.

macOS shows how busy the GPU is, without saying which process is using it.
