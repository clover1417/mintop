# Using mintop

Run `mintop` in a UTF-8 terminal with at least 58 columns and 15 rows. A wider terminal shows more disk and network columns.

There are three pages. **Tasks** has your apps and processes, **System** is the machine itself. **GPU** shows each graphics adapter with the programs using it.

## Moving around

| Key | What it does |
| --- | --- |
| `1` `2` `3` | Open Tasks, System or GPU. `←` and `→` also change page |
| `↑` `↓` `j` `k` | Move through the list |
| `PgUp` `PgDn` `Home` `End` | Jump through the list |
| `Tab` | Switch between apps and single processes. Your filter stays |
| `Enter` | Open a group, or look inside a process |
| `Space` | Freeze the view. Press it again to go back to live numbers |
| `Esc` | Go back |
| `?` | Help |
| `q` | Quit |

The mouse works too. Click a heading to sort, a group to open it, a tab to change page, or the arrows beside a GPU to switch to another one. The wheel scrolls.

## Finding something

Press `/` and type a process name, an executable name or an exact PID. `Enter` keeps the filter and `Esc` clears it. Tasks and GPU each remember their own filter and sort order.

## Sorting

Press the same key again to reverse the order.

| Key | Sorts by |
| --- | --- |
| `v` | Dedicated GPU memory |
| `g` | GPU activity |
| `i` | Integrated GPU activity, on machines that have both kinds |
| `c` | CPU |
| `m` | RAM |
| `d` | Disk reads |
| `w` | Disk writes |
| `n` | TCP traffic, linux only |
| `a` | Name |
| `p` | PID |

Sorting by something hidden brings its column into view. On windows, reads and writes count all of a process's I/O, because that is what windows reports.

## More than one GPU

`[` and `]` move between adapters. On Tasks this changes the charts. On GPU it also narrows the list to programs using that adapter. Press `3` again to see everything.

## Ending a process

`x` asks the selected app to exit. `X` forces it. mintop then asks you to confirm with `y` on linux and macOS, or `Ctrl+y` on windows. Any other key cancels.

Before it acts, mintop checks the owner, start time and executable again, so a PID that was reused in the meantime is left alone.

## Appearance

Kitty gets smooth shaded charts and Nerd Font icons. Every other terminal gets block charts and standard symbols. Set `NO_COLOR` for a version without color.
