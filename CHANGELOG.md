# Changelog

## 0.2.1

- Network traffic for each app on windows and macOS. Windows needs a terminal opened as administrator.
- `sudo mintop` on linux counts UDP and very short connections too. It also shows CPU power and everybody's processes, and uses the theme you already picked.
- macs show GPU memory and GPU activity for each app.
- moore threads cards show their load, memory, temperature and power. I don't have one to try, so please tell me if something looks off.
- Root and administrators can end other users' processes. The question says whose it is.
- RAM on windows and macOS is now the number Task Manager and Activity Monitor show, without the `~`.
- Small windows work, down to 24 columns and 6 rows.
- On old linux kernels without `pidfd_open`, like the one in jetpack 4, you can end processes now.

## 0.2.0

- Press `t` for themes. There's one for each color of the rainbow, the popular ones like catppuccin, gruvbox and tokyo night, and one that uses your terminal's own colors.
- If your terminal is see-through, dark themes are too. Press `b` in the theme list until the background is solid if you don't want that.
- btop theme files work. Put them in `~/.config/mintop/themes`.
- On a light terminal, mintop starts with a light theme.

## 0.1.0

First release.

- See which app is using your GPU memory (or anything else). Open it to find the exact process.
- Every GPU gets its own history and its own list of programs. NVIDIA, AMD, intel, jetson and apple silicon.
- Sort by any column, filter by name or PID, freeze the screen, use the mouse.
- Ask an app to exit, or force it. mintop checks it is still the same process before touching it.
- `mintop --once` prints one plain report for scripts and bug reports.
- Smooth charts in kitty, block charts everywhere else. `NO_COLOR` works.

macOS shows how busy the GPU is, without saying which process is using it.
