# fileboi

A terminal file explorer that renders markdown with its tables intact. It shows the folder above, the current folder and a live preview, and it never changes your files.

```
┌─────────┬──────┬───────────────────────────────────┐
│ Service │ Port │ Notes                             │
├─────────┼──────┼───────────────────────────────────┤
│ web     │ 8080 │ ✅ Serves the site and redirects… │
│ 日本語  │ 5432 │ Wide characters line up too       │
└─────────┴──────┴───────────────────────────────────┘
```

A long table cell ends in an ellipsis. Press `t` to see all of it.

## Install

You need Linux and a current stable [Rust](https://rustup.rs).

```bash
cargo install --locked --git https://github.com/petrusjohannesmaas/fileboi
```

## Use

```bash
fileboi                  # browse this folder
fileboi README.md        # read one file
fileboi cat README.md    # print it, with --wrap-tables for full cells
fileboi list --json      # list a folder for a script
```

| Key | What it does |
|---|---|
| `↑` `↓` or `j` `k` | Move, or scroll in the reader |
| `→` `l` `Enter` | Open a folder, or read a file |
| `←` `h` | Go up a folder, or leave the reader |
| `Space` `b` | A page down or up |
| `J` `K` | Scroll the preview |
| `t` | Show long table cells in full, or cut them |
| `/` | Filter the folder by name |
| `.` | Show or hide hidden files |
| `e` | Edit the file in `$VISUAL`, `$EDITOR` or Helix |
| `?` | All the keys |
| `q` | Close or quit |

Colours follow your terminal's theme, and `NO_COLOR` turns them off. Images show as their alt text, and a file over 4 MiB shows only its first 4 MiB.

## Licence

[MIT](LICENSE)
